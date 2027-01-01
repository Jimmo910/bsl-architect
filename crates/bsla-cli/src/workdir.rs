//! Manage the temporary run directory and clean it up on exit.

use anyhow::{Context, Result};
use bsla_core::fs;
use std::path::{Path, PathBuf};
use tempfile::{Builder, TempDir};

/// Drop removes the directory unless retention was requested before the run.
#[derive(Debug)]
pub struct WorkDir {
    path: PathBuf,
    _temporary: Option<TempDir>,
}

impl WorkDir {
    pub fn new(keep_temp: bool) -> Result<Self> {
        Self::new_in(std::env::temp_dir(), keep_temp)
    }

    pub fn new_in(parent: impl AsRef<Path>, keep_temp: bool) -> Result<Self> {
        let directory = Builder::new()
            .prefix("bsl-architect-")
            .tempdir_in(fs::extended(parent))
            .context("Could not create the temporary run directory")?;
        let path = directory.path().to_path_buf();
        let temporary = if keep_temp {
            let preserved = directory.keep();
            eprintln!("Kept temporary directory: {}", fs::display_path(&preserved));
            None
        } else {
            Some(directory)
        };
        Ok(Self {
            path,
            _temporary: temporary,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
