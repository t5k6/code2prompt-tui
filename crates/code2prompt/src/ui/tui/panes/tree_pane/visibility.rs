use super::{Arena, Idx, TreePane};
use crate::ui::tui::state::TreeViewState;
use rustc_hash::FxHashSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

// --- Hashing ---
fn calculate_filter_hash(active_exts: &FxHashSet<&str>) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut sorted_exts: Vec<_> = active_exts.iter().collect();
    sorted_exts.sort_unstable();
    sorted_exts.hash(&mut hasher);
    hasher.finish()
}

// --- Rebuilding Bitmask Cache ---
fn rebuild_allowed_bits(pane: &mut TreePane, arena: &Arena, active_exts: &FxHashSet<&str>) {
    // Ensure bitvec is sized to the arena
    if pane.allowed_nodes_bits.len() != arena.len() {
        pane.allowed_nodes_bits.resize(arena.len(), false);
    }

    if active_exts.is_empty() {
        pane.allowed_nodes_bits.fill(true);
        return;
    }

    pane.allowed_nodes_bits.fill(false);

    // Iterate through all files in the arena (skipping root idx 0)
    for idx in (code2prompt_core::core::arena::ROOT_IDX + 1)..arena.len() {
        if let Some(node) = arena.get(idx) {
            if node.data.is_dir() {
                continue; // Only process files
            }

            // Check if file extension matches active extensions. Files without
            // an extension use the "(none)" key and are filterable like any
            // other file type.
            let ext = code2prompt_core::common::ext_stats::extension_key(
                node.data.as_file().and_then(|f| f.extension.as_deref()),
            );
            if active_exts.contains(ext) {

                // This file is a match. Mark itself and all its ancestors as allowed.
                let mut cur = Some(idx);
                while let Some(current_idx) = cur {
                    if pane.allowed_nodes_bits.get(current_idx).as_deref() == Some(&true) {
                        break;
                    }
                    pane.allowed_nodes_bits.set(current_idx, true);
                    cur = arena.get(current_idx).and_then(|n| n.parent);
                }
            }
        }
    }
}

// --- Gathering Visible Nodes (DFS) ---
fn gather_visible_nodes(pane: &mut TreePane, arena: &Arena, view_state: &TreeViewState) {
    pane.visible_nodes.clear();
    let allowed_bits = &pane.allowed_nodes_bits;

    // Recursive traversal
    fn traverse(
        arena: &Arena,
        view_state: &TreeViewState,
        idx: Idx,
        visible_nodes: &mut Vec<Idx>,
        allowed_bits: &bitvec::vec::BitVec,
    ) {
        if !allowed_bits.get(idx).as_deref().copied().unwrap_or(false) {
            return;
        }

        visible_nodes.push(idx);

        let node = arena.get(idx).unwrap();
        // Check expanded flag in TreeViewState (NEW) instead of Arena
        if node.data.is_dir() && view_state.is_expanded(idx) {
            // Manual children iteration
            if let Some(first) = node.first_child {
                let mut child = Some(first);
                while let Some(c) = child {
                    traverse(arena, view_state, c, visible_nodes, allowed_bits);
                    child = arena.get(c).and_then(|n| n.next_sibling);
                }
            }
        }
    }

    // Start with children of root
    if let Some(root) = arena.get(0)
        && let Some(first) = root.first_child
    {
        let mut child = Some(first);
        while let Some(c) = child {
            traverse(arena, view_state, c, &mut pane.visible_nodes, allowed_bits);
            child = arena.get(c).and_then(|n| n.next_sibling);
        }
    }
}

// --- Restoring Cursor ---
fn restore_cursor(pane: &mut TreePane, old_cursor_id: Option<Idx>) {
    let new_cursor = old_cursor_id
        .and_then(|id| pane.visible_nodes.iter().position(|&idx| idx == id))
        .unwrap_or(0);

    if pane.visible_nodes.is_empty() {
        pane.cursor = 0;
    } else {
        pane.cursor = new_cursor.min(pane.visible_nodes.len() - 1);
    }
}

// --- Public API for the tree_pane module ---
pub(super) fn rebuild_list(
    pane: &mut TreePane,
    arena: &Arena,
    view_state: &TreeViewState,
    active_exts: &FxHashSet<&str>,
) {
    let current_filter_hash = calculate_filter_hash(active_exts);
    let old_cursor_id = pane.get_current_node_idx();

    if pane.last_filter_hash != current_filter_hash {
        rebuild_allowed_bits(pane, arena, active_exts);
        pane.last_filter_hash = current_filter_hash;
    }

    gather_visible_nodes(pane, arena, view_state);
    restore_cursor(pane, old_cursor_id);
}

pub(super) fn toggle_expand(
    pane: &mut TreePane,
    arena: &mut Arena,
    view_state: &mut TreeViewState,
) {
    if let Some(&idx) = pane.visible_nodes.get(pane.cursor)
        && let Some(node) = arena.get(idx)
        && node.data.is_dir()
    {
        // Update TreeViewState
        view_state.toggle_expanded(idx);
    }
}

pub(super) fn collapse_or_move_to_parent(
    pane: &mut TreePane,
    arena: &mut Arena,
    view_state: &mut TreeViewState,
) -> bool {
    if let Some(&idx) = pane.visible_nodes.get(pane.cursor) {
        let mut should_collapse = false;

        // 1. Check if the current node is an expanded directory using TreeViewState
        if let Some(node) = arena.get(idx)
            && node.data.is_dir()
            && view_state.is_expanded(idx)
        {
            should_collapse = true;
        }

        // 2. Perform Mutation (Collapse)
        if should_collapse {
            // Update TreeViewState
            view_state.set_expanded(idx, false);
            return true; // Action taken: Collapsed
        }

        // 3. Fallback: Move to parent
        if let Some(node) = arena.get(idx)
            && let Some(p) = node.parent.filter(|&p| p != 0)
            && let Some(pos) = pane.visible_nodes.iter().position(|&x| x == p)
        {
            pane.cursor = pos;
            return true; // Action taken: Moved cursor
        }
    }
    false // No action taken in this pane
}
