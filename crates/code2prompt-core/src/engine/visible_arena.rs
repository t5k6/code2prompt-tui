//! A read-only, visibility-filtered view of an Arena.
//!
//! Output and display code receives this type exclusively.
//! The only file iterator exposed is filtered — it is structurally
//! impossible to accidentally sum or list hidden files.

use crate::core::arena::{Arena, Idx, Node};
use crate::engine::visibility::VisibilityMask;
use std::path::PathBuf;

/// A read-only, visibility-filtered view of an Arena.
///
/// Output and display code receives this type exclusively.
/// The only file iterator exposed is filtered — it is structurally
/// impossible to accidentally sum or list hidden files.
#[derive(Clone, Copy)]
pub struct VisibleArena<'a> {
    arena: &'a Arena,
    mask: &'a VisibilityMask,
}

impl<'a> VisibleArena<'a> {
    #[inline]
    pub fn new(arena: &'a Arena, mask: &'a VisibilityMask) -> Self {
        Self { arena, mask }
    }

    // ── Filtered Iteration (the only file iterator) ─────────

    /// Iterate only over visible files.
    /// This is the **only** file iterator this type exposes.
    pub fn iter_visible_files(&self) -> impl Iterator<Item = (Idx, &'a Node)> + '_ {
        self.arena
            .iter_files()
            .filter(move |(idx, _)| self.mask.is_visible(*idx))
    }

    // ── Derived Queries (each is O(N), called at most once per output path) ──

    /// Sum of raw token counts across visible files.
    pub fn visible_token_count(&self) -> usize {
        self.iter_visible_files()
            .map(|(_, n)| n.token_count())
            .sum()
    }

    /// Number of visible files.
    pub fn visible_file_count(&self) -> usize {
        self.iter_visible_files().count()
    }

    /// Absolute paths of visible files. Only called by JSON output.
    pub fn visible_file_paths(&self) -> Vec<String> {
        self.iter_visible_files()
            .map(|(idx, _)| {
                self.arena
                    .path_to_absolute(idx)
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    // ── Structural Pass-Throughs (read-only, unfiltered) ────

    /// Returns `true` if the node at the given index is visible.
    #[inline]
    pub fn is_visible(&self, idx: Idx) -> bool {
        self.mask.is_visible(idx)
    }

    /// Returns a reference to the node at the given index, if it exists.
    #[inline]
    pub fn get(&self, idx: Idx) -> Option<&'a Node> {
        self.arena.get(idx)
    }

    /// Iterates over the children of the node at the given index (unfiltered).
    /// Pair with `is_visible()` for filtered traversal.
    pub fn children(&self, idx: Idx) -> impl Iterator<Item = Idx> + '_ {
        self.arena.children(idx)
    }

    /// Returns the absolute path of the node at the given index.
    pub fn path_to_absolute(&self, idx: Idx) -> PathBuf {
        self.arena.path_to_absolute(idx)
    }

    /// Returns the number of nodes in the underlying arena.
    #[inline]
    pub fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if the underlying arena is empty (only root node).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Escape hatch for structural queries that need the full tree
    /// (e.g., tree-view rendering, summary file count).
    /// Deliberately named to make unfiltered access explicit.
    pub fn unfiltered_arena(&self) -> &'a Arena {
        self.arena
    }
}
