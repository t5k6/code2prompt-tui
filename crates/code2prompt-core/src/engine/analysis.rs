//! Pure codebase analysis: token-map data computation.
//!
//! This module computes the token-map entries (which nodes to display under
//! a line/percent budget, per-entry token counts and percentages) from a
//! [`VisibleArena`]. It knows nothing about terminals, colours, or bars —
//! rendering lives in `code2prompt::ui::token_map_view`.

use std::cmp::Reverse;

use serde::Serialize;

use crate::common::HashMap;
use crate::core::arena::Idx;
use crate::engine::visible_arena::VisibleArena;

#[derive(Debug, Clone, Copy, serde::Deserialize, Serialize)]
pub struct EntryMetadata {
    pub is_dir: bool,
    pub is_symlink: bool,
}

#[derive(Debug)]
pub struct TokenMapEntry {
    pub path: String,
    pub name: String,
    pub tokens: usize,
    pub percentage: f64,
    pub depth: usize,
    pub is_last: bool,
    pub metadata: EntryMetadata,
}

/// Builds the flat token-map entry list for `view`, keeping at most
/// `max_lines` rows (default 20) and dropping nodes below `min_percent`
/// (default 0.1%) of total visible tokens. Undisplayed visible tokens are
/// aggregated into a trailing `(other files)` entry.
pub fn generate_token_map_with_limit(
    view: &VisibleArena<'_>,
    max_lines: Option<usize>,
    min_percent: Option<f64>,
) -> Vec<TokenMapEntry> {
    let max_lines = max_lines.unwrap_or(20);
    let min_percent = min_percent.unwrap_or(0.1);

    // Derived from the view — cannot desync with visibility filter
    let root_tokens = view.visible_token_count();
    if root_tokens == 0 {
        return Vec::new();
    }

    // Select which nodes to show based on priority (token count)
    let allowed_indices = select_nodes_to_display(view, root_tokens, max_lines, min_percent);

    let mut result_entries = Vec::new();

    // Start recursion from root's children (we don't display root itself usually)
    // Collect root children sorted by tokens for the visualization
    let mut children: Vec<Idx> = view.children(0).collect();
    children.sort_by_key(|&idx| Reverse(view.get(idx).unwrap().token_count()));

    let count = children.len();
    for (i, &child_idx) in children.iter().enumerate() {
        rebuild_filtered_tree(
            view,
            child_idx,
            &allowed_indices,
            &mut result_entries,
            0,
            root_tokens,
            i == count - 1,
        );
    }

    // Calculate "Other files" — only visible files that weren't displayed
    let displayed_tokens: usize = result_entries
        .iter()
        .filter(|e| !e.metadata.is_dir)
        .map(|e| e.tokens)
        .sum();

    let all_visible_tokens: usize = view
        .iter_visible_files()
        .map(|(_, n)| n.token_count())
        .sum();

    let hidden_tokens = all_visible_tokens.saturating_sub(displayed_tokens);
    if hidden_tokens > 0 {
        result_entries.push(TokenMapEntry {
            path: "(other files)".to_string(),
            name: "(other files)".to_string(),
            tokens: hidden_tokens,
            percentage: (hidden_tokens as f64 / root_tokens as f64) * 100.0,
            depth: 0,
            is_last: true,
            metadata: EntryMetadata {
                is_dir: false,
                is_symlink: false,
            },
        });
    }

    result_entries
}

fn select_nodes_to_display(
    view: &VisibleArena<'_>,
    total_tokens: usize,
    max_lines: usize,
    min_percent: f64,
) -> HashMap<Idx, usize> {
    let min_tokens = if total_tokens == 0 {
        0
    } else {
        (total_tokens as f64 * min_percent / 100.0).ceil() as usize
    };

    // Priority Queue to select best nodes.
    // We want to traverse breadth-first/best-first.
    let mut heap = std::collections::BinaryHeap::new();

    // Init with root children
    for child_idx in view.children(0) {
        if !view.is_visible(child_idx) {
            continue;
        }
        let node = view.get(child_idx).unwrap();
        let t = node.token_count();
        if t >= min_tokens {
            heap.push((t, child_idx, 0)); // (tokens, idx, depth)
        }
    }

    let mut allowed = HashMap::default();

    while allowed.len() < max_lines && !heap.is_empty() {
        let (_tokens, idx, depth) = heap.pop().unwrap();

        if allowed.contains_key(&idx) {
            continue;
        }
        allowed.insert(idx, depth);

        // Add children
        for child_idx in view.children(idx) {
            if !view.is_visible(child_idx) {
                continue;
            }
            let child = view.get(child_idx).unwrap();
            let t = child.token_count();
            if t >= min_tokens {
                heap.push((t, child_idx, depth + 1));
            }
        }
    }
    allowed
}

fn rebuild_filtered_tree(
    view: &VisibleArena<'_>,
    idx: Idx,
    allowed_indices: &HashMap<Idx, usize>,
    entries: &mut Vec<TokenMapEntry>,
    depth: usize,
    total_tokens: usize,
    is_last: bool,
) {
    if !allowed_indices.contains_key(&idx) || !view.is_visible(idx) {
        return;
    }

    let node = view.get(idx).unwrap();
    let tokens = node.token_count();

    let percentage = if total_tokens > 0 {
        (tokens as f64 / total_tokens as f64) * 100.0
    } else {
        0.0
    };

    entries.push(TokenMapEntry {
        path: view.unfiltered_arena().path_to_string(idx),
        name: node.name.to_string(),
        tokens,
        percentage,
        depth,
        is_last,
        metadata: EntryMetadata {
            is_dir: node.is_dir(),
            is_symlink: false,
        },
    });

    // Process children, sorted by tokens descending
    let mut children: Vec<Idx> = view
        .children(idx)
        .filter(|c| allowed_indices.contains_key(c))
        .collect();

    children.sort_by_key(|&c| Reverse(view.get(c).unwrap().token_count()));

    let count = children.len();
    for (i, &child_idx) in children.iter().enumerate() {
        rebuild_filtered_tree(
            view,
            child_idx,
            allowed_indices,
            entries,
            depth + 1,
            total_tokens,
            i == count - 1,
        );
    }
}
