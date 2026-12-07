//! VisibilityMask: Single source of truth for node visibility.

use crate::core::arena::{Arena, Idx, ROOT_IDX};
use std::collections::HashSet;

/// A mask indicating which nodes are visible.
/// Index corresponds to Arena node index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibilityMask(Vec<bool>);

impl VisibilityMask {
    /// Creates a mask where everything is visible (used for CLI without filtering).
    pub fn all_visible(arena_len: usize) -> Self {
        Self(vec![true; arena_len])
    }

    /// Wraps a raw per-index bit vector (index = arena node index).
    /// Callers must size it to the arena; out-of-range indices read as
    /// invisible via `is_visible`.
    pub fn new(bits: Vec<bool>) -> Self {
        Self(bits)
    }

    /// Returns true if the node at the given index is visible.
    #[inline]
    pub fn is_visible(&self, idx: Idx) -> bool {
        self.0.get(idx).copied().unwrap_or(false)
    }

    /// Returns the number of entries in the mask.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns true if the mask is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Computes the effective selection mask from TreeViewState.
    /// A node is effectively selected if it is selected or if any of its ancestors are.
    pub fn compute_effective_selection(
        arena: &Arena,
        selected: &[bool], // from TreeViewState.selected bits
    ) -> Vec<bool> {
        let mut mask = vec![false; arena.len()];
        // Iterate forward. Since parents always have lower indices than children,
        // we can propagate selection downward in a single pass.
        for i in 0..arena.len() {
            let is_explicitly_selected = selected.get(i).copied().unwrap_or(false);
            let parent_selected = arena
                .get(i)
                .and_then(|n| n.parent.map(|p| mask[p]))
                .unwrap_or(false);

            if is_explicitly_selected || parent_selected {
                mask[i] = true;
            }
        }
        mask
    }

    /// Computes the final visibility mask from TUI selection state.
    ///
    /// # Arguments
    /// * `arena` - The file tree arena
    /// * `effective_tree_selection` - Pre-computed effective selection mask (from compute_effective_selection)
    /// * `active_exts` - Set of allowed file extensions (empty = all allowed)
    pub fn compute(
        arena: &Arena,
        effective_tree_selection: &[bool],
        active_exts: &HashSet<&str>,
    ) -> Self {
        let len = arena.len();
        let mut mask = vec![false; len];

        // Phase 1: Mark files based on tree selection + extension filter
        for (idx, slot) in mask.iter_mut().enumerate().skip(ROOT_IDX + 1) {
            let Some(node) = arena.get(idx) else {
                continue;
            };
            if node.is_dir() {
                continue; // Skip directories in this phase
            }

            let is_tree_selected = effective_tree_selection.get(idx).copied().unwrap_or(false);
            let ext = crate::common::ext_stats::extension_key(
                node.data
                    .as_file()
                    .and_then(|f| f.extension.as_deref()),
            );
            let is_ext_selected = active_exts.is_empty() || active_exts.contains(ext);

            *slot = is_tree_selected && is_ext_selected;
        }

        // Phase 2: Bubble up directory visibility (bottom-up pass)
        // A directory is visible if ANY of its children are visible
        for idx in (1..len).rev() {
            if let Some(node) = arena.get(idx)
                && node.is_dir()
            {
                let mut has_visible_child = false;
                for child_idx in arena.children(idx) {
                    if mask.get(child_idx).copied().unwrap_or(false) {
                        has_visible_child = true;
                        break;
                    }
                }
                mask[idx] = has_visible_child;
            }
        }

        Self(mask)
    }
}
