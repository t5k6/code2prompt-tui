// Selection system for unified Arena with mutable access

use super::{Arena, Idx, TreePane};
use crate::ui::tui::state::TreeViewState;

/// Updates parent partial selection flags by walking up the tree from a changed node.
/// A parent is:
/// - Fully selected if ALL children are selected
/// - Partially selected if SOME (but not all) children have any selection
/// - Not selected if NO children have any selection
pub fn update_parent_partial_flags(
    arena: &Arena,
    view_state: &mut TreeViewState,
    changed_idx: Idx,
) {
    // Walk up the tree to the root
    let mut current = arena.get(changed_idx).and_then(|n| n.parent);

    while let Some(parent_idx) = current {
        let mut any_selected = false;
        let mut all_selected = true;

        // Check all children of this parent (a parent always has at least one child)
        for child_idx in arena.children(parent_idx) {
            if view_state.is_selected(child_idx) {
                // Fully selected: contributes to both any_selected and all_selected
                any_selected = true;
            } else if view_state.has_partial_selection(child_idx) {
                // Partially selected: contributes to any_selected but NOT all_selected
                any_selected = true;
                all_selected = false;
            } else {
                // No selection: breaks all_selected
                all_selected = false;
            }
        }

        // Set parent state based on children
        if all_selected && any_selected {
            // All children selected - parent is fully selected
            view_state.set_selected(parent_idx, true);
            // set_selected automatically clears partial flag
        } else if any_selected {
            // Some children selected - parent is partially selected
            view_state.set_selected(parent_idx, false);
            view_state.set_partial(parent_idx, true);
        } else {
            // No children selected - parent has no selection
            view_state.clear_selection_flags(parent_idx);
        }

        // Move up to next parent
        current = arena.get(parent_idx).and_then(|n| n.parent);
    }
}

// Update descendant flags recursively
// Uses TreeViewState as the single source of truth for selection state
pub fn update_descendant_flags(
    arena: &mut Arena,
    view_state: &mut TreeViewState,
    root: Idx,
    select: bool,
) {
    let mut stack = vec![root];
    while let Some(idx) = stack.pop() {
        // Update TreeViewState
        if select {
            view_state.set_selected(idx, true);
            // Clearing partial flag is handled by set_selected
        } else {
            view_state.clear_selection_flags(idx);
        }

        // Collect children to continue recursion
        // We only need to traverse children if this is a directory
        if let Some(node) = arena.get(idx)
            && let Some(first) = node.first_child
        {
            let mut curr = Some(first);
            while let Some(c) = curr {
                stack.push(c);
                curr = arena.get(c).and_then(|n| n.next_sibling);
            }
        }
    }
}

// --- Public API for the tree_pane module ---

/// Toggles the selection state of the currently focused node.
/// Returns `true` when a node was toggled, `false` when the pane is empty.
pub(super) fn toggle(
    pane: &mut TreePane,
    arena: &mut Arena,
    view_state: &mut TreeViewState,
) -> bool {
    let Some(idx) = pane.get_current_node_idx() else {
        return false;
    };

    // 1. Determine the new state based on TreeViewState
    let new_state = !view_state.is_selected(idx);

    // 2. Update the target node AND all descendants in TreeViewState
    update_descendant_flags(arena, view_state, idx, new_state);

    // 3. Update parent partial selection flags (bubble up)
    update_parent_partial_flags(arena, view_state, idx);

    true
}
