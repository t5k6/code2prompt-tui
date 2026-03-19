//! Selection engine: explicit user actions layered over base visibility.
//!
//! Base selection (traversal include/exclude patterns, extension filters,
//! TUI toggles) is represented as a [`VisibilityMask`] over the arena. This
//! engine adds *user actions* — include/exclude decisions for specific
//! paths — with deterministic precedence:
//!
//! 1. **Specificity first**: an action on a deeper path wins over one on a
//!    shallower path (`src/main.rs` beats `src`, `src` beats `.`).
//! 2. **Recency second**: at equal specificity, the later action wins.
//!
//! An action on a directory applies to its whole subtree; an action on a
//! file applies to that file. Paths are normalised relative paths with `/`
//! separators. Resolving an arena against the engine produces a new mask
//! ([`SelectionEngine::to_mask`]); the TUI's own toggle state is untouched.

use crate::core::arena::Arena;
use crate::engine::visibility::VisibilityMask;

/// Whether a user action includes or excludes its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionActionKind {
    Include,
    Exclude,
}

/// One explicit include/exclude decision for a path (or subtree).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionAction {
    /// Normalised relative path (`/` separators, no leading `./` or trailing `/`).
    pub path: String,
    pub kind: SelectionActionKind,
    /// Monotonic sequence number recording action order (recency).
    pub seq: u64,
}

/// Path-specificity score: number of non-empty path components.
fn specificity(path: &str) -> usize {
    path.split('/').filter(|c| !c.is_empty()).count()
}

/// Normalises a user/arena path for comparison: `/` separators, no leading
/// `./`, no trailing `/`.
fn normalize_path(path: &str) -> String {
    let p = crate::common::path_utils::normalize_path_separators(path.into());
    let p = p.strip_prefix("./").unwrap_or(&p);
    p.trim_end_matches('/').to_string()
}

/// True when an action on `action_path` governs `file_path`: exact file
/// match, or `file_path` is inside the `action_path` directory subtree.
fn applies_to(action_path: &str, file_path: &str) -> bool {
    file_path == action_path
        || file_path
            .strip_prefix(action_path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Layered selection decisions over a base visibility mask.
#[derive(Debug, Clone, Default)]
pub struct SelectionEngine {
    actions: Vec<SelectionAction>,
    next_seq: u64,
}

impl SelectionEngine {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, path: &str, kind: SelectionActionKind) -> &mut Self {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.actions.push(SelectionAction {
            path: normalize_path(path),
            kind,
            seq,
        });
        self
    }

    /// Record an explicit include for `path` (file or directory subtree).
    pub fn include(&mut self, path: &str) -> &mut Self {
        self.push(path, SelectionActionKind::Include)
    }

    /// Record an explicit exclude for `path` (file or directory subtree).
    pub fn exclude(&mut self, path: &str) -> &mut Self {
        self.push(path, SelectionActionKind::Exclude)
    }

    /// Flip the effective selection of `path` given its base state: records
    /// whichever action reverses `base_selected` at this path.
    pub fn toggle(&mut self, path: &str, base_selected: bool) -> &mut Self {
        if base_selected {
            self.exclude(path)
        } else {
            self.include(path)
        }
    }

    /// Drops all user actions; resolution falls back to the base mask.
    pub fn clear_user_actions(&mut self) {
        self.actions.clear();
    }

    pub fn has_user_actions(&self) -> bool {
        !self.actions.is_empty()
    }

    pub fn actions(&self) -> &[SelectionAction] {
        &self.actions
    }

    /// Resolves the effective selection for `path`.
    ///
    /// Among actions governing `path`, the most specific wins; ties are
    /// broken by recency (highest `seq`). With no governing action the
    /// `base_selected` value is returned unchanged.
    pub fn is_selected(&self, path: &str, base_selected: bool) -> bool {
        let path = normalize_path(path);
        let winner = self
            .actions
            .iter()
            .filter(|a| applies_to(&a.path, &path))
            .max_by_key(|a| (specificity(&a.path), a.seq));
        match winner {
            Some(action) => action.kind == SelectionActionKind::Include,
            None => base_selected,
        }
    }

    /// Resolves this engine against `arena` on top of `base`, producing the
    /// effective visibility mask. Directories are visible when any
    /// descendant file is selected (same bubble-up rule as
    /// [`VisibilityMask::compute`]).
    pub fn to_mask(&self, arena: &Arena, base: &VisibilityMask) -> VisibilityMask {
        let len = arena.len();
        let mut bits = vec![false; len];

        // Phase 1: files follow engine-over-base resolution.
        for idx in 1..len {
            let Some(node) = arena.get(idx) else { continue };
            if node.is_dir() {
                continue;
            }
            let rel = normalize_path(&arena.path_to_string(idx));
            bits[idx] = self.is_selected(&rel, base.is_visible(idx));
        }

        // Phase 2: bubble directory visibility up from visible files.
        for idx in (1..len).rev() {
            if let Some(node) = arena.get(idx)
                && node.is_dir()
            {
                bits[idx] = arena.children(idx).any(|c| bits.get(c).copied().unwrap_or(false));
            }
        }

        VisibilityMask::new(bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::arena::{Arena, FileData};
    use std::path::Path;
    use std::sync::Arc;

    fn engine_with(actions: &[(&str, SelectionActionKind)]) -> SelectionEngine {
        let mut e = SelectionEngine::new();
        for (path, kind) in actions {
            e.push(path, *kind);
        }
        e
    }

    #[test]
    fn no_actions_returns_base() {
        let e = SelectionEngine::new();
        assert!(e.is_selected("src/main.rs", true));
        assert!(!e.is_selected("src/main.rs", false));
    }

    #[test]
    fn include_and_exclude_exact_files() {
        let e = engine_with(&[
            ("src/main.rs", SelectionActionKind::Include),
            ("src/lib.rs", SelectionActionKind::Exclude),
        ]);
        assert!(e.is_selected("src/main.rs", false));
        assert!(!e.is_selected("src/lib.rs", true));
        // Ungoverned path keeps base.
        assert!(e.is_selected("src/other.rs", true));
    }

    #[test]
    fn directory_action_covers_subtree() {
        let e = engine_with(&[("src", SelectionActionKind::Exclude)]);
        assert!(!e.is_selected("src/deep/nested/file.rs", true));
        assert!(e.is_selected("other/file.rs", true));
        // Prefix-similar siblings are not covered.
        assert!(e.is_selected("src2/file.rs", true));
    }

    #[test]
    fn specificity_beats_recency() {
        // Older deep include beats newer shallow exclude.
        let e = engine_with(&[
            ("src/main.rs", SelectionActionKind::Include),
            ("src", SelectionActionKind::Exclude),
        ]);
        assert!(e.is_selected("src/main.rs", false));
        assert!(!e.is_selected("src/lib.rs", true));
    }

    #[test]
    fn recency_breaks_specificity_ties() {
        let mut e = SelectionEngine::new();
        e.exclude("a.rs");
        e.include("a.rs");
        assert!(e.is_selected("a.rs", false));
        e.exclude("a.rs");
        assert!(!e.is_selected("a.rs", true));
    }

    #[test]
    fn toggle_records_opposite_of_base() {
        let mut e = SelectionEngine::new();
        e.toggle("a.rs", true);
        assert!(!e.is_selected("a.rs", true));
        e.toggle("b.rs", false);
        assert!(e.is_selected("b.rs", false));
    }

    #[test]
    fn paths_are_normalised() {
        let mut e = SelectionEngine::new();
        e.exclude("./src/");
        assert!(!e.is_selected("src/main.rs", true));
        assert!(!e.is_selected("./src/main.rs", true));
    }

    fn test_arena() -> Arena {
        let mut arena = Arena::new(std::path::PathBuf::from("/test"));
        for p in ["src/main.rs", "src/lib.rs", "docs/guide.txt"] {
            arena.add_file(
                Path::new(p),
                FileData {
                    extension: Path::new(p)
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(str::to_string),
                    size: 10,
                    mtime: None,
                    token_count: Some(1),
                    code: Some(Arc::from("x")),
                },
            );
        }
        arena.aggregate_stats();
        arena
    }

    fn visible_paths(arena: &Arena, mask: &VisibilityMask) -> Vec<String> {
        let mut out = Vec::new();
        for idx in 1..arena.len() {
            if mask.is_visible(idx) && !arena.get(idx).unwrap().is_dir() {
                out.push(arena.path_to_string(idx));
            }
        }
        out.sort();
        out
    }

    #[test]
    fn to_mask_exclude_dir_select_file_inside() {
        let arena = test_arena();
        let base = VisibilityMask::all_visible(arena.len());
        let mut e = SelectionEngine::new();
        e.exclude("src");
        e.include("src/main.rs");
        let mask = e.to_mask(&arena, &base);
        assert_eq!(visible_paths(&arena, &mask), ["docs/guide.txt", "src/main.rs"]);
    }

    #[test]
    fn to_mask_without_actions_equals_base_files() {
        let arena = test_arena();
        let base = VisibilityMask::all_visible(arena.len());
        let mask = SelectionEngine::new().to_mask(&arena, &base);
        assert_eq!(visible_paths(&arena, &mask), visible_paths(&arena, &base));
    }

    #[test]
    fn to_mask_respects_base_when_no_action_governs() {
        let arena = test_arena();
        // Base hides docs/guide.txt only.
        let mut bits = vec![true; arena.len()];
        for idx in 1..arena.len() {
            if arena.path_to_string(idx) == "docs/guide.txt" {
                bits[idx] = false;
            }
        }
        let base = VisibilityMask::new(bits);
        let mask = SelectionEngine::new().to_mask(&arena, &base);
        assert!(!visible_paths(&arena, &mask).iter().any(|p| p == "docs/guide.txt"));
        assert!(visible_paths(&arena, &mask).iter().any(|p| p == "src/main.rs"));
    }
}
