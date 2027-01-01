//! Inclusive commit size limits shared by history metrics.
use crate::HistorySettings;

impl HistorySettings {
    /// Accept commits within both size limits.
    pub fn includes_commit(&self, files: u32, objects: usize) -> bool {
        files <= self.max_files_per_commit && objects as u64 <= u64::from(self.max_objects_per_commit)
    }
}
