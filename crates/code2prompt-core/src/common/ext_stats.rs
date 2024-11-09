//! Extension statistics used by the TUI (file counts per extension).
//!
//! Note: these are **file counts**, not token counts. Token totals are derived
//! from the arena after traversal (`node.total_tokens`).

use crate::common::HashMap;

/// A map holding the file count for each file extension.
pub type ExtFileCounts = HashMap<String, usize>;

/// Defines sorting policies for lists of extension statistics.
pub enum ExtSort {
    NameAscCaseInsensitive,
    TokensDescThenNameAsc,
}

/// Converts an `ExtFileCounts` map to a `Vec` and sorts it according to the specified policy.
pub fn counts_to_vec(counts: &ExtFileCounts, sort: ExtSort) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = counts.iter().map(|(k, &v)| (k.clone(), v)).collect();
    match sort {
        ExtSort::NameAscCaseInsensitive => {
            v.sort_by(|a, b| crate::common::cmp_name_ci(&a.0, &b.0));
        }
        ExtSort::TokensDescThenNameAsc => {
            v.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| crate::common::cmp_name_ci(&a.0, &b.0))
            });
        }
    }
    v
}

/// A streaming-friendly accumulator for collecting extension file counts,
/// ideal for worker threads.
#[derive(Default, Debug)]
pub struct ExtFileAgg {
    counts: ExtFileCounts,
}

impl ExtFileAgg {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one file for the given extension.
    /// Takes `&str` so the hot path avoids cloning extension strings.
    pub fn add(&mut self, ext: Option<&str>) {
        if let Some(e) = ext.filter(|e| !e.is_empty()) {
            match self.counts.get_mut(e) {
                Some(count) => *count = count.saturating_add(1),
                None => {
                    self.counts.insert(e.to_owned(), 1);
                }
            }
        }
    }

    /// Takes the counts from the accumulator, leaving it empty.
    pub fn take_counts(&mut self) -> ExtFileCounts {
        std::mem::take(&mut self.counts)
    }
}
