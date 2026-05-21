//! File walker for the Torus indexer.
//!
//! Uses the `ignore` crate to respect `.gitignore`, `.torusignore`, and
//! project-level exclude patterns from config.

use std::path::{Path, PathBuf};

use anyhow::Result;
use ignore::WalkBuilder;
use tracing::debug;

use torus_config::IndexerConfig;

use crate::error::IndexError;

/// Walks a project directory and returns all indexable file paths.
pub struct FileWalker<'a> {
    root: &'a Path,
    config: &'a IndexerConfig,
}

impl<'a> FileWalker<'a> {
    pub fn new(root: &'a Path, config: &'a IndexerConfig) -> Self {
        Self { root, config }
    }

    /// Collect all eligible file paths.
    pub fn collect(&self) -> Result<Vec<PathBuf>> {
        let max_bytes = self.config.max_file_bytes;

        let walker = WalkBuilder::new(self.root)
            .hidden(false)          // index hidden files (e.g. .env.example)
            .git_ignore(true)       // respect .gitignore
            .git_global(true)       // respect global gitignore
            .ignore(true)           // respect .ignore
            .add_custom_ignore_filename(".torusignore")
            .build();

        let mut paths = Vec::new();

        for entry in walker {
            let entry = entry.map_err(|e| IndexError::Walk(e.to_string()))?;
            let path = entry.path();

            if !path.is_file() {
                continue;
            }

            // Apply size limit.
            if let Ok(meta) = entry.metadata() {
                if meta.len() > max_bytes {
                    debug!("skipping large file ({} bytes): {}", meta.len(), path.display());
                    continue;
                }
            }

            // Skip binary files.
            if is_likely_binary(path) {
                debug!("skipping binary: {}", path.display());
                continue;
            }

            // Apply project-level exclude patterns.
            let rel = path.strip_prefix(self.root).unwrap_or(path);
            if self.is_excluded(rel) {
                continue;
            }

            paths.push(path.to_path_buf());
        }

        debug!("walker found {} eligible files", paths.len());
        Ok(paths)
    }

    fn is_excluded(&self, rel_path: &Path) -> bool {
        let path_str = rel_path.display().to_string();
        for pattern in &self.config.exclude_patterns {
            // Simple glob matching — upgrade to `globset` for production.
            if glob_match(pattern, &path_str) {
                return true;
            }
        }
        false
    }
}

/// Heuristic check for binary files: look for null bytes in the first 8 KiB.
fn is_likely_binary(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut buf = [0u8; 8192];
    let Ok(n) = f.read(&mut buf) else { return false };
    buf[..n].contains(&0u8)
}

/// Very lightweight glob matching (supports `**`, `*`, `?`).
/// For production, replace with the `globset` crate.
fn glob_match(pattern: &str, path: &str) -> bool {
    // Normalise separators.
    let path = path.replace('\\', "/");
    let pattern = pattern.replace('\\', "/");

    // Split both into segments and match.
    glob_match_segments(
        &pattern.split('/').collect::<Vec<_>>(),
        &path.split('/').collect::<Vec<_>>(),
    )
}

fn glob_match_segments(pat: &[&str], path: &[&str]) -> bool {
    if pat.is_empty() && path.is_empty() {
        return true;
    }
    if pat.is_empty() {
        return false;
    }
    if pat[0] == "**" {
        // Match zero or more path segments.
        for i in 0..=path.len() {
            if glob_match_segments(&pat[1..], &path[i..]) {
                return true;
            }
        }
        return false;
    }
    if path.is_empty() {
        return false;
    }
    if segment_match(pat[0], path[0]) {
        return glob_match_segments(&pat[1..], &path[1..]);
    }
    false
}

fn segment_match(pat: &str, seg: &str) -> bool {
    if pat == "*" {
        return true;
    }
    // Simple character-by-character match with `*` and `?`.
    let pat_chars: Vec<char> = pat.chars().collect();
    let seg_chars: Vec<char> = seg.chars().collect();
    seg_char_match(&pat_chars, &seg_chars)
}

fn seg_char_match(pat: &[char], seg: &[char]) -> bool {
    match (pat.first(), seg.first()) {
        (None, None) => true,
        (Some('*'), _) => {
            // `*` in a segment does NOT cross `/`; handled above.
            for i in 0..=seg.len() {
                if seg_char_match(&pat[1..], &seg[i..]) {
                    return true;
                }
            }
            false
        }
        (Some('?'), Some(_)) => seg_char_match(&pat[1..], &seg[1..]),
        (Some(p), Some(s)) if p == s => seg_char_match(&pat[1..], &seg[1..]),
        _ => false,
    }
}