//! Per-invocation session context.
//!
//! A [`Session`] is created once per CLI invocation and threaded through all
//! subsystems. It carries:
//! - Resolved configuration
//! - Project root path
//! - A unique session ID for telemetry
//! - The shared event bus
//! - The data directory (where the index and DB live)

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use uuid::Uuid;

use torus_config::{find_project_root, Config};

use crate::event::EventBus;

/// The central context object threaded through all subsystems.
/// Cheaply clonable via `Arc`.
#[derive(Clone)]
pub struct Session {
    inner: Arc<SessionInner>,
}

struct SessionInner {
    pub id: Uuid,
    pub config: Config,
    pub project_root: PathBuf,
    pub data_dir: PathBuf,
    pub event_bus: EventBus,
}

impl Session {
    /// Build a [`Session`] starting from `cwd`.
    ///
    /// Errors if configuration cannot be resolved or the data directory
    /// cannot be created.
    pub fn new(cwd: PathBuf) -> Result<Self> {
        let config = Config::resolve()?;

        let project_root = find_project_root(&cwd)
            .unwrap_or_else(|| cwd.clone());

        let data_dir = config.data_dir(&project_root);

        // Ensure the data directory exists.
        std::fs::create_dir_all(&data_dir)?;

        let event_bus = EventBus::new();

        Ok(Self {
            inner: Arc::new(SessionInner {
                id: Uuid::new_v4(),
                config,
                project_root,
                data_dir,
                event_bus,
            }),
        })
    }

    pub fn id(&self) -> Uuid {
        self.inner.id
    }

    pub fn config(&self) -> &Config {
        &self.inner.config
    }

    pub fn project_root(&self) -> &PathBuf {
        &self.inner.project_root
    }

    pub fn data_dir(&self) -> &PathBuf {
        &self.inner.data_dir
    }

    pub fn event_bus(&self) -> &EventBus {
        &self.inner.event_bus
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.inner.id)
            .field("project_root", &self.inner.project_root)
            .field("data_dir", &self.inner.data_dir)
            .finish()
    }
}