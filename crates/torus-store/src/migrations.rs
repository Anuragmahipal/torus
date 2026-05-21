//! SQLite schema migrations for Torus.
//!
//! Migrations are numbered and idempotent. The `schema_version` user-version
//! pragma tracks the applied version.

use anyhow::{Context, Result};
use rusqlite::Connection;
use tracing::info;

const MIGRATIONS: &[(&str, &str)] = &[
    ("001_initial", include_str!("migrations/001_initial.sql")),
    ("002_memory",  include_str!("migrations/002_memory.sql")),
];

pub fn run(conn: &Connection) -> Result<()> {
    let current: i32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .context("reading schema version")?;

    for (i, (name, sql)) in MIGRATIONS.iter().enumerate() {
        let version = (i + 1) as i32;
        if current < version {
            info!("applying migration {name}");
            conn.execute_batch(sql)
                .with_context(|| format!("migration {name}"))?;
            conn.execute_batch(&format!("PRAGMA user_version = {version};"))?;
        }
    }

    Ok(())
}