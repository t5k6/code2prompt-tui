//! Extension statistics used by the TUI (file counts per extension).
//!
//! Note: these are **file counts**, not token counts. Token totals are derived
//! from the arena after traversal (`node.total_tokens`).

use crate::common::HashMap;

/// A map holding the file count for each file extension.
pub type ExtFileCounts = HashMap<String, usize>;

/// Key used in the TUI extension pane for files without a file extension.
pub const NO_EXTENSION_KEY: &str = "(none)";

/// Maps a file extension to the key used by extension statistics and filters.
///
/// Files without an extension are grouped under [`NO_EXTENSION_KEY`] so they
/// appear in the File Types pane and can be selected/filtered like any other
/// type instead of being silently hidden.
pub fn extension_key(ext: Option<&str>) -> &str {
    match ext {
        Some(e) if !e.is_empty() => e,
        _ => NO_EXTENSION_KEY,
    }
}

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
        let key = extension_key(ext);
        match self.counts.get_mut(key) {
            Some(count) => *count = count.saturating_add(1),
            None => {
                self.counts.insert(key.to_owned(), 1);
            }
        }
    }

    /// Takes the counts from the accumulator, leaving it empty.
    pub fn take_counts(&mut self) -> ExtFileCounts {
        std::mem::take(&mut self.counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_key_groups_extensionless_files() {
        assert_eq!(extension_key(None), NO_EXTENSION_KEY);
        assert_eq!(extension_key(Some("")), NO_EXTENSION_KEY);
        assert_eq!(extension_key(Some("rs")), "rs");
    }

    #[test]
    fn agg_counts_extensionless_files_under_sentinel_key() {
        let mut agg = ExtFileAgg::new();
        agg.add(None);
        agg.add(Some("rs"));
        agg.add(Some(""));
        let counts = agg.take_counts();
        assert_eq!(counts.get(NO_EXTENSION_KEY), Some(&2));
        assert_eq!(counts.get("rs"), Some(&1));
        assert!(!counts.contains_key(""));
    }
}
