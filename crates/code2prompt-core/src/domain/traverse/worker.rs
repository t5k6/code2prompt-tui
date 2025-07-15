use super::{Batch, FileEntry, TraverseError};
use crate::common::ext_stats::ExtFileAgg;
use crossbeam_channel::Sender;

pub(super) struct Worker {
    tx: Sender<Batch>,
    pub(super) files: Vec<FileEntry>,
    pub(super) ext_agg: ExtFileAgg,
    /// Reusable buffer for path normalization to avoid allocations
    pub(super) path_buf: String,
}

impl Worker {
    /// Reports an error encountered during traversal
    pub(super) fn report_error(&self, error: TraverseError) {
        let _ = self.tx.send(Batch::Error(error));
    }
}

impl Worker {
    pub(super) fn new(tx: Sender<Batch>) -> Self {
        Self {
            tx,
            files: Vec::with_capacity(128),
            ext_agg: ExtFileAgg::new(),
            path_buf: String::with_capacity(256), // Pre-allocate for typical path lengths
        }
    }

    /// Flushes currently buffered files to the main thread.
    pub(super) fn flush_files(&mut self) {
        if self.files.is_empty() {
            return;
        }
        let batch = std::mem::take(&mut self.files);
        if let Err(e) = self.tx.send(Batch::Files(batch)) {
            #[cfg(feature = "logging")]
            tracing::error!("Worker failed to send file batch: {}", e);
        }
    }

    /// Flushes aggregated extension stats.
    pub(super) fn flush_stats(&mut self) {
        let counts = self.ext_agg.take_counts();
        if counts.is_empty() {
            return;
        }
        if let Err(e) = self.tx.send(Batch::Ext(counts)) {
            #[cfg(feature = "logging")]
            tracing::error!("Worker failed to send stats batch: {}", e);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.flush_files();
        self.flush_stats();
    }
}
