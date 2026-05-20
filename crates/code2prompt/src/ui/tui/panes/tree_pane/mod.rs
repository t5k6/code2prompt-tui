pub mod selection;
mod visibility;

use crate::ui::tui::input::AppCommand;
use crate::ui::tui::panes::PaneController;
use bitvec::prelude::*;
use rustc_hash::FxHashSet;
use std::path::PathBuf;

use code2prompt_core::core::arena::{Arena, Idx, Node};
use code2prompt_core::domain::model::LastSelection;
use crate::ui::tui::state::TreeViewState;

#[derive(Debug)]
pub struct TreePane {
    pub(super) visible_nodes: Vec<Idx>,
    pub(super) allowed_nodes_bits: BitVec,
    pub cursor: usize,
    last_filter_hash: u64,
}

impl TreePane {
    fn bulk_update_selection<F>(
        &mut self,
        arena: &mut Arena,
        view_state: &mut TreeViewState,
        update_logic: F,
    ) -> bool
    where
        F: Fn(&Node) -> Option<bool>, // Returns Some(new_selection_state) if update is needed
    {
        if self.visible_nodes.is_empty() {
            return false;
        }

        let updates: Vec<(Idx, bool)> = self
            .visible_nodes
            .iter()
            .filter_map(|&idx| {
                arena
                    .get(idx)
                    .and_then(|node| update_logic(node).map(|select| (idx, select)))
            })
            .collect();

        if updates.is_empty() {
            return false;
        }

        for (idx, select) in updates {
            selection::update_descendant_flags(arena, view_state, idx, select);
        }

        // Update parent partial flags for all affected nodes
        // We only need to update once from the root, as all changes bubble up
        if let Some(&first_idx) = self.visible_nodes.first() {
            selection::update_parent_partial_flags(arena, view_state, first_idx);
        }

        self.cursor = self.cursor.min(self.visible_nodes.len() - 1);
        true
    }

    pub fn new(_last_sel: Option<&LastSelection>) -> Self {
        Self {
            visible_nodes: Vec::new(),
            allowed_nodes_bits: BitVec::new(),
            cursor: 0,
            last_filter_hash: u64::MAX,
        }
    }

    pub fn rebuild_visible_from_str_set(
        &mut self,
        arena: &Arena,
        view_state: &TreeViewState,
        active_exts: &FxHashSet<&str>,
    ) {
        visibility::rebuild_list(self, arena, view_state, active_exts);
    }

    pub fn toggle_expand(&mut self, arena: &mut Arena, view_state: &mut TreeViewState) {
        visibility::toggle_expand(self, arena, view_state);
    }

    pub fn collapse_or_move_to_parent(
        &mut self,
        arena: &mut Arena,
        view_state: &mut TreeViewState,
    ) -> bool {
        visibility::collapse_or_move_to_parent(self, arena, view_state)
    }

    // --- Queries & Helpers ---

    #[inline]
    pub fn get_current_node_idx(&self) -> Option<Idx> {
        self.visible_nodes.get(self.cursor).copied()
    }

    #[inline]
    pub fn has_partial_selection(&self, view_state: &TreeViewState, idx: Idx) -> bool {
        view_state.has_partial_selection(idx)
    }

    pub fn get_selected_paths(&self, arena: &Arena, view_state: &TreeViewState) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for idx in (code2prompt_core::core::arena::ROOT_IDX + 1)..arena.len() {
            if view_state.is_selected(idx) {
                out.push(arena.path_to_absolute(idx));
            }
        }
        out
    }

    pub fn get_selected_node_indices(&self, view_state: &TreeViewState) -> Vec<Idx> {
        // Bit-vector iteration already yields ascending indices.
        view_state.get_selected_indices()
    }

    /// Returns true if the tree contains no nodes (besides the virtual root).
    pub(in crate::ui::tui) fn is_empty(&self, arena: &Arena) -> bool {
        // The arena always has a virtual root at index 0.
        // So, a length of 1 means the tree is functionally empty.
        arena.len() <= 1
    }

    /// Provides read-only access to the list of visible node indices for rendering.
    pub(in crate::ui::tui) fn visible_nodes(&self) -> &[Idx] {
        &self.visible_nodes
    }

    // --- Navigation and Selection Methods ---

    pub fn toggle_current_selection(
        &mut self,
        arena: &mut Arena,
        view_state: &mut TreeViewState,
    ) -> bool {
        selection::toggle(self, arena, view_state)
    }

    /// Selects all currently visible nodes in the tree.
    pub(crate) fn select_all(&mut self, arena: &mut Arena, view_state: &mut TreeViewState) -> bool {
        self.bulk_update_selection(arena, view_state, |_node| {
            // Always return Some(true) since we're checking view_state in the caller
            Some(true)
        })
    }

    /// Deselects all currently visible nodes in the tree.
    pub(crate) fn deselect_all(
        &mut self,
        arena: &mut Arena,
        view_state: &mut TreeViewState,
    ) -> bool {
        self.bulk_update_selection(arena, view_state, |_node| {
            // Always return Some(false) since we're checking view_state in the caller
            Some(false)
        })
    }

    /// Inverts the selection for all currently visible nodes.
    pub(crate) fn invert_selection(
        &mut self,
        arena: &mut Arena,
        view_state: &mut TreeViewState,
    ) -> bool {
        // Capture current selection state before modifying
        let selected_indices: FxHashSet<Idx> =
            view_state.get_selected_indices().into_iter().collect();

        if self.visible_nodes.is_empty() {
            return false;
        }

        // Invert selection for each visible node
        for &idx in &self.visible_nodes {
            let is_currently_selected = selected_indices.contains(&idx);
            selection::update_descendant_flags(arena, view_state, idx, !is_currently_selected);
        }

        // Update parent partial flags after all inversions
        if let Some(&first_idx) = self.visible_nodes.first() {
            selection::update_parent_partial_flags(arena, view_state, first_idx);
        }

        self.cursor = self.cursor.min(self.visible_nodes.len() - 1);
        true
    }
}

impl PaneController for TreePane {
    fn len(&self) -> usize {
        self.visible_nodes.len()
    }

    fn handle_command(
        &mut self,
        cmd: &AppCommand,
        arena: &mut Arena,
        view_state: &mut TreeViewState,
    ) -> bool {
        use crate::ui::tui::input::{SelectionCommand, TreeCommand};
        match cmd {
            AppCommand::NextItem | AppCommand::ScrollDown => {
                <Self as PaneController>::next(self);
                false
            }
            AppCommand::PreviousItem | AppCommand::ScrollUp => {
                <Self as PaneController>::previous(self);
                false
            }
            AppCommand::ToggleSelection => self.toggle_current_selection(arena, view_state),
            AppCommand::Tree(TreeCommand::ToggleExpand) => {
                self.toggle_expand(arena, view_state);
                true
            }
            AppCommand::Tree(TreeCommand::CollapseOrMoveToParent) => {
                self.collapse_or_move_to_parent(arena, view_state)
            }
            AppCommand::Selection(sel_cmd) => match sel_cmd {
                SelectionCommand::SelectAll => self.select_all(arena, view_state),
                SelectionCommand::DeselectAll => self.deselect_all(arena, view_state),
                SelectionCommand::InvertSelection => self.invert_selection(arena, view_state),
                SelectionCommand::SwitchToTree => false,
            },
            _ => false,
        }
    }

    fn get_cursor(&self) -> usize {
        self.cursor
    }

    fn set_cursor(&mut self, cursor: usize) {
        self.cursor = cursor;
    }
}
