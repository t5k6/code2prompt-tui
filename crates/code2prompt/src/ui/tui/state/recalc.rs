use rustc_hash::FxHashSet;

use crate::ui::tui::state::DomainState;

/// This is the heart of the TUI's state synchronization. It recalculates all
/// derived data (extension counts, directory visibility, footer totals) based on the
/// primary user-driven state (directory selections, extension toggles).
pub fn run_recalculation(domain: &mut DomainState) {
    // --- Phase 1: Determine Effective Tree Selections ---
    let selected_bits = domain.tree_view_state.selection_mask();
    let effective_selections =
        code2prompt_core::engine::visibility::VisibilityMask::compute_effective_selection(
            domain.arena,
            &selected_bits,
        );

    // --- Phase 2: Update Extension Pane Counts ---
    {
        let arena = domain.arena();
        let mut new_ext_totals: Vec<usize> = vec![0; domain.extensions.items.len() + 1];
        let mut new_ext_selected: Vec<usize> = vec![0; domain.extensions.items.len() + 1];

        // Iterate over all files in the arena (skipping root)
        for (idx, node) in arena.iter_files() {
            if let Some(ext) = node.data.as_file().and_then(|f| f.extension.as_deref())
                && let Some(&slot) = domain.ext_slot_map.get(ext)
            {
                let tokens = node.token_count();

                // Update total tokens for this extension
                if let Some(total) = new_ext_totals.get_mut(slot as usize) {
                    *total += tokens;
                }

                // Update selected tokens (only if file's directory is selected)
                if effective_selections[idx]
                    && let Some(selected) = new_ext_selected.get_mut(slot as usize)
                {
                    *selected += tokens;
                }
            }
        }

        // Apply new totals and selected counts. `ext_slot` is 1-based.
        for (i, item) in domain.extensions.items.iter_mut().enumerate() {
            item.1 = new_ext_totals.get(i + 1).copied().unwrap_or(0);
        }
        for (i, selected_tok) in domain.extensions.selected_tokens.iter_mut().enumerate() {
            *selected_tok = new_ext_selected.get(i + 1).copied().unwrap_or(0);
        }
        // Force an update of the extension pane's internal counters
        domain.extensions.update_counts();
    }

    // --- Phase 3: Aggregate Final Directory Visibility and Update Footer ---
    // A file is visible if: (TreeSelected) AND (ExtensionSelected).
    // Build the active extension set once and reuse it for every file.
    let active_exts: FxHashSet<&str> = domain
        .extensions
        .items
        .iter()
        .zip(&domain.extensions.selected)
        .filter_map(|((ext, _), &selected)| selected.then_some(ext.as_str()))
        .collect();

    // Ensure dir_stats is sized correctly
    if domain.dir_stats.len() != domain.arena.len() {
        domain
            .dir_stats
            .resize(domain.arena.len(), Default::default());
    }

    {
        let arena = &*domain.arena;

        for &idx in &domain.post_order_indices {
            let mut agg_files = 0;
            let mut agg_tokens = 0;
            let mut agg_filtered_tokens = 0;

            // Iterate over children to sum up their visible stats. Iterating the
            // sibling chain directly avoids allocating a Vec per directory.
            for child_idx in arena.children(idx) {
                if let Some(child) = arena.get(child_idx) {
                    if child.is_dir() {
                        // For directory children, their stats are already computed (post-order).
                        if let Some(stats) = domain.dir_stats.get(child_idx) {
                            agg_files += stats.visible_files;
                            agg_tokens += stats.visible_tokens;
                            // Accumulate the filtered tokens from subdirectories
                            agg_filtered_tokens += stats.filtered_tokens;
                        }
                    } else {
                        // For file children, compute visibility now.
                        let is_selected_by_tree = effective_selections[child_idx];
                        let ext = child
                            .data
                            .as_file()
                            .and_then(|f| f.extension.as_deref())
                            .unwrap_or("");

                        let is_selected_by_ext =
                            active_exts.is_empty() || active_exts.contains(ext);

                        if is_selected_by_tree && is_selected_by_ext {
                            agg_files += 1;
                            agg_tokens += child.token_count();
                        }

                        if is_selected_by_ext {
                            agg_filtered_tokens += child.token_count();
                        }
                    }
                }
            }

            // Update dir_stats instead of Arena's DirData
            if let Some(stats) = domain.dir_stats.get_mut(idx) {
                stats.visible_files = agg_files;
                stats.visible_tokens = agg_tokens;
                stats.filtered_tokens = agg_filtered_tokens;
            }
        }

        // Update global selection count from root dir_stats
        if let Some(root_stats) = domain.dir_stats.first() {
            domain.total_selected_files = root_stats.visible_files;
        }
    }

    // Rebuild the visible node list for the TUI renderer.
    {
        let arena = &*domain.arena;
        domain.directories.rebuild_visible_from_str_set(
            arena,
            &domain.tree_view_state,
            &active_exts,
        );
    }

    // Update footer total visible files count (based purely on extension filter)
    domain.total_visible_files = domain
        .arena()
        .iter_files()
        .filter(|(_, node)| {
            if active_exts.is_empty() {
                return true;
            } // Allow all if no filters
            node.data
                .as_file()
                .and_then(|f| f.extension.as_deref())
                .is_some_and(|ext| active_exts.contains(ext))
        })
        .count();
}
