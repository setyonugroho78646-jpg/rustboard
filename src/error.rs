//! Typed application errors. Runtime code returns these instead of panicking.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Could not determine the local configuration directory")]
    ConfigDir,

    #[error("Could not read {path}: {source}")]
    ConfigRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Configuration file {path} is damaged or not valid JSON: {source}")]
    ConfigParse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("Configuration was written by a newer RustBoard (version {found}); this build supports up to version {supported}")]
    ConfigTooNew { found: u32, supported: u32 },

    #[error("Could not write configuration to {path}: {source}")]
    ConfigWrite {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, AppError>;
