use std::path::Path;

use anyhow::{Context, Result};

use crate::common::format::format_path_label;
use crate::core::arena::{Arena, Idx, NodeData};
use crate::engine::visibility::VisibilityMask;
use termtree::Tree;

/// Recursively converts an arena node to a termtree::Tree, skipping hidden nodes.
fn arena_to_termtree(arena: &Arena, visibility: &VisibilityMask, idx: Idx) -> Option<Tree<String>> {
    let node = arena.get(idx)?;

    // Skip hidden nodes using visibility mask
    if !visibility.is_visible(idx) {
        return None;
    }

    let mut tree = Tree::new(node.name.to_string());
    if let Some(first_child) = node.first_child {
        let mut child_idx = first_child;
        let mut leaves = Vec::new();
        while let Some(current_node) = arena.get(child_idx) {
            // Recurse and only add if visible
            if let Some(child_tree) = arena_to_termtree(arena, visibility, child_idx) {
                leaves.push(child_tree);
            }
            child_idx = current_node.next_sibling.unwrap_or(0);
            if child_idx == 0 {
                break;
            }
        }
        tree.leaves = leaves;
    }
    Some(tree)
}

/// Builds a string representation of the directory tree for display.
pub fn build_tree_view(
    root_path: &Path,
    arena: Option<&Arena>,
    visibility: Option<&VisibilityMask>,
    full_directory_tree: bool,
) -> Result<String> {
    let Some(arena) = arena else {
        return Ok("".to_string());
    };

    // If no visibility mask provided, create one where everything is visible
    let default_visibility;
    let visibility = match visibility {
        Some(v) => v,
        None => {
            default_visibility = VisibilityMask::all_visible(arena.len());
            &default_visibility
        }
    };

    use termtree::Tree;

    let canonical_root = root_path
        .canonicalize()
        .with_context(|| format!("Failed to canonicalize root path: {}", root_path.display()))?;

    // ─────────────────────────────  1. Fast path (flat list)  ──────────────────
    if !full_directory_tree {
        // Create the root tree using the public constructor.
        let mut root_tree = Tree::new(format_path_label(&canonical_root, &canonical_root)?);

        // Prepare the leaves from the arena.
        let mut leaves: Vec<_> = arena
            .iter_files()
            // Filter using visibility mask
            .filter(|(idx, _)| visibility.is_visible(*idx))
            .map(|(idx, _)| Tree::new(arena.path_to_string(idx)))
            .collect();
        leaves.sort_by(|a, b| crate::common::cmp_name_ci(&a.root, &b.root));

        // Assign to the public `leaves` field.
        root_tree.leaves = leaves;

        return Ok(root_tree.to_string());
    }

    // ─────────────────────────────  2. Full directory tree  ────────────────────
    // Build the root tree and recursively add children.
    let mut root_tree = Tree::new(format_path_label(&canonical_root, &canonical_root)?);

    // Get all direct children of root (both files and directories)
    let root_node = arena.get(0).expect("Root node must exist in arena");

    // Separate files (leaves) and directories (with subtrees)
    let mut file_leaves = Vec::new();
    let mut dir_subtrees = Vec::new();

    if let Some(first_child) = root_node.first_child {
        let mut child_idx = first_child;
        while let Some(child_node) = arena.get(child_idx) {
            // Skip hidden nodes at the top level using visibility mask
            if visibility.is_visible(child_idx) {
                match child_node.data {
                    NodeData::Dir(_) => {
                        if let Some(subtree) = arena_to_termtree(arena, visibility, child_idx) {
                            dir_subtrees.push(subtree);
                        }
                    }
                    NodeData::File(_) => {
                        file_leaves.push(Tree::new(arena.path_to_string(child_idx)));
                    }
                }
            }
            child_idx = child_node.next_sibling.unwrap_or(0);
            if child_idx == 0 {
                break;
            }
        }
    }

    // Add directory subtrees first, then file leaves
    root_tree.leaves = dir_subtrees;
    root_tree.leaves.extend(file_leaves);

    Ok(root_tree.to_string())
}
