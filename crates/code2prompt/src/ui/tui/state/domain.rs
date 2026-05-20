use super::TreeViewState;
use code2prompt_core::common::HashMap;
use code2prompt_core::core::arena::{Arena, Idx};

use crate::ui::tui::panes::{ExtensionsPane, TreePane};

/// Per-directory statistics for TUI rendering.
/// Replaces the old DirData fields that were stored in Arena.
#[derive(Debug, Clone, Default)]
pub struct DirStats {
    pub visible_files: usize,
    pub visible_tokens: usize,
    pub filtered_tokens: usize,
}

// The data being manipulated
pub struct DomainState<'a> {
    pub extensions: ExtensionsPane,
    pub directories: TreePane,
    pub arena: &'a mut Arena,
    pub total_selected_files: usize,
    pub total_visible_files: usize,
    pub needs_recalc: bool,
    pub ext_slot_map: HashMap<String, u16>,

    // Traversal Caches (Indices only, cheap)
    pub post_order_indices: Vec<Idx>,

    /// UI state for tree view (expansion, selection)
    pub tree_view_state: TreeViewState,

    /// Per-directory statistics for TUI rendering.
    /// Indexed by arena node index.
    pub dir_stats: Vec<DirStats>,
}

impl<'a> DomainState<'a> {
    pub fn arena(&self) -> &Arena {
        self.arena
    }

    pub fn arena_mut(&mut self) -> &mut Arena {
        self.arena
    }

    pub fn rebuild_traversal_caches(&mut self) {
        self.post_order_indices.clear();

        fn traverse_post_order(arena: &Arena, idx: Idx, result: &mut Vec<Idx>) {
            if let Some(node) = arena.get(idx)
                && node.is_dir()
            {
                for child_idx in arena.children(idx) {
                    traverse_post_order(arena, child_idx, result);
                }
            }
            result.push(idx);
        }

        traverse_post_order(self.arena, 0, &mut self.post_order_indices);
    }
}
