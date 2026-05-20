use code2prompt_core::core::arena::Idx;
use bitvec::prelude::*;

/// Manages UI-specific state for tree nodes independently of the Arena.
///
/// This struct separates view concerns (expansion, selection) from the domain model (Arena).
/// Uses compact bit-vectors for memory efficiency: ~3.75KB for 10,000 nodes vs ~10KB with flags.
///
/// # Design Rationale
/// - Arena should be UI-agnostic and represent the pure file tree structure
/// - TreeViewState can be created/destroyed without affecting Arena
/// - Multiple TreeViewStates can exist for the same Arena (future: split-pane views)
/// - BitVec provides O(1) access with minimal memory overhead
#[derive(Debug, Clone)]
pub struct TreeViewState {
    /// Expansion state: true = expanded, false = collapsed
    /// Only meaningful for directory nodes
    expanded: BitVec,

    /// Selection state: true = selected, false = not selected
    /// Applies to both files and directories
    selected: BitVec,

    /// Partial selection state: true = some (but not all) descendants selected
    /// Only meaningful for directory nodes
    partial: BitVec,

    /// Total number of nodes tracked
    node_count: usize,
}

impl TreeViewState {
    /// Creates a new TreeViewState for the given number of nodes.
    ///
    /// All nodes start unselected and collapsed.
    pub fn new(node_count: usize) -> Self {
        Self {
            expanded: BitVec::repeat(false, node_count),
            selected: BitVec::repeat(false, node_count),
            partial: BitVec::repeat(false, node_count),
            node_count,
        }
    }

    /// Resize state vectors when arena grows (e.g., after rescan).
    ///
    /// New nodes are initialized as collapsed and unselected.
    pub fn resize(&mut self, new_count: usize) {
        if new_count > self.node_count {
            self.expanded.resize(new_count, false);
            self.selected.resize(new_count, false);
            self.partial.resize(new_count, false);
            self.node_count = new_count;
        } else if new_count < self.node_count {
            // Shrink if arena got smaller
            self.expanded.truncate(new_count);
            self.selected.truncate(new_count);
            self.partial.truncate(new_count);
            self.node_count = new_count;
        }
    }

    /// Returns the number of nodes tracked by this state.
    pub fn len(&self) -> usize {
        self.node_count
    }

    /// Returns true if no nodes are tracked.
    pub fn is_empty(&self) -> bool {
        self.node_count == 0
    }

    // ==================== Expansion State ====================

    /// Returns true if the node at the given index is expanded.
    #[inline]
    pub fn is_expanded(&self, idx: Idx) -> bool {
        self.expanded.get(idx).map(|b| *b).unwrap_or(false)
    }

    /// Sets the expansion state of a node.
    #[inline]
    pub fn set_expanded(&mut self, idx: Idx, expanded: bool) {
        if idx < self.node_count {
            self.expanded.set(idx, expanded);
        }
    }

    /// Toggles the expansion state of a node.
    /// Returns the new state, or None if index is out of bounds.
    pub fn toggle_expanded(&mut self, idx: Idx) -> Option<bool> {
        if let Some(mut bit) = self.expanded.get_mut(idx) {
            *bit = !*bit;
            Some(*bit)
        } else {
            None
        }
    }

    /// Expands all ancestors of the given node.
    /// Useful for "reveal in tree" functionality.
    pub fn expand_ancestors(&mut self, idx: Idx, get_parent: impl Fn(Idx) -> Option<Idx>) {
        let mut current = get_parent(idx);
        while let Some(parent_idx) = current {
            self.set_expanded(parent_idx, true);
            current = get_parent(parent_idx);
        }
    }

    // ==================== Selection State ====================

    /// Returns true if the node at the given index is selected.
    #[inline]
    pub fn is_selected(&self, idx: Idx) -> bool {
        self.selected.get(idx).map(|b| *b).unwrap_or(false)
    }

    /// Sets the selection state of a node.
    #[inline]
    pub fn set_selected(&mut self, idx: Idx, selected: bool) {
        if idx < self.node_count {
            self.selected.set(idx, selected);
            // Clear partial flag when explicitly setting selection
            if selected {
                self.partial.set(idx, false);
            }
        }
    }

    /// Returns true if the node has partial selection (some descendants selected).
    #[inline]
    pub fn has_partial_selection(&self, idx: Idx) -> bool {
        self.partial.get(idx).map(|b| *b).unwrap_or(false)
    }

    /// Sets the partial selection flag for a node.
    #[inline]
    pub fn set_partial(&mut self, idx: Idx, partial: bool) {
        if idx < self.node_count {
            self.partial.set(idx, partial);
        }
    }

    /// Clears both selection and partial selection flags.
    #[inline]
    pub fn clear_selection_flags(&mut self, idx: Idx) {
        if idx < self.node_count {
            self.selected.set(idx, false);
            self.partial.set(idx, false);
        }
    }

    /// Returns true if the node is selected OR has partial selection.
    #[inline]
    pub fn has_any_selection(&self, idx: Idx) -> bool {
        self.is_selected(idx) || self.has_partial_selection(idx)
    }

    // ==================== Batch Operations ====================

    /// Returns all indices of selected nodes.
    pub fn get_selected_indices(&self) -> Vec<Idx> {
        self.selected.iter_ones().collect()
    }

    /// Returns the selected state as a dense mask aligned to node indices.
    pub fn selection_mask(&self) -> Vec<bool> {
        let mut mask = vec![false; self.node_count];
        for idx in self.selected.iter_ones() {
            mask[idx] = true;
        }
        mask
    }

    /// Clears all selection and partial selection flags.
    pub fn clear_all_selections(&mut self) {
        self.selected.fill(false);
        self.partial.fill(false);
    }

    /// Clears all expansion flags (collapses entire tree).
    pub fn collapse_all(&mut self) {
        self.expanded.fill(false);
    }

    /// Expands all nodes.
    pub fn expand_all(&mut self) {
        self.expanded.fill(true);
    }

    /// Returns the number of currently selected nodes.
    pub fn selected_count(&self) -> usize {
        self.selected.count_ones()
    }

    /// Returns the number of currently expanded nodes.
    pub fn expanded_count(&self) -> usize {
        self.expanded.count_ones()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_state() {
        let state = TreeViewState::new(10);
        assert_eq!(state.len(), 10);
        assert!(!state.is_empty());

        // All nodes should start collapsed and unselected
        for i in 0..10 {
            assert!(!state.is_expanded(i));
            assert!(!state.is_selected(i));
            assert!(!state.has_partial_selection(i));
        }
    }

    #[test]
    fn test_expansion() {
        let mut state = TreeViewState::new(5);

        state.set_expanded(1, true);
        assert!(state.is_expanded(1));
        assert!(!state.is_expanded(0));

        let new_state = state.toggle_expanded(1);
        assert_eq!(new_state, Some(false));
        assert!(!state.is_expanded(1));
    }

    #[test]
    fn test_selection() {
        let mut state = TreeViewState::new(5);

        state.set_selected(2, true);
        assert!(state.is_selected(2));
        assert!(!state.is_selected(1));

        state.set_partial(3, true);
        assert!(state.has_partial_selection(3));
        assert!(state.has_any_selection(3));

        state.clear_selection_flags(2);
        assert!(!state.is_selected(2));
    }

    #[test]
    fn test_resize() {
        let mut state = TreeViewState::new(5);
        state.set_selected(2, true);
        state.set_expanded(1, true);

        // Grow
        state.resize(10);
        assert_eq!(state.len(), 10);
        assert!(state.is_selected(2));
        assert!(state.is_expanded(1));
        assert!(!state.is_selected(8)); // New nodes unselected

        // Shrink
        state.resize(3);
        assert_eq!(state.len(), 3);
        assert!(!state.is_selected(5)); // Out of bounds
    }

    #[test]
    fn test_batch_operations() {
        let mut state = TreeViewState::new(10);

        state.set_selected(2, true);
        state.set_selected(5, true);
        state.set_selected(7, true);

        let selected = state.get_selected_indices();
        assert_eq!(selected, vec![2, 5, 7]);
        assert_eq!(state.selected_count(), 3);

        state.clear_all_selections();
        assert_eq!(state.selected_count(), 0);
    }

    #[test]
    fn test_selection_mask() {
        let mut state = TreeViewState::new(6);
        state.set_selected(1, true);
        state.set_selected(4, true);

        assert_eq!(
            state.selection_mask(),
            vec![false, true, false, false, true, false]
        );
    }

    #[test]
    fn test_expand_ancestors() {
        let mut state = TreeViewState::new(10);

        // Simulate tree: 0 -> 1 -> 2 -> 3
        let get_parent = |idx: Idx| -> Option<Idx> {
            match idx {
                3 => Some(2),
                2 => Some(1),
                1 => Some(0),
                _ => None,
            }
        };

        state.expand_ancestors(3, get_parent);

        assert!(state.is_expanded(0));
        assert!(state.is_expanded(1));
        assert!(state.is_expanded(2));
        assert!(!state.is_expanded(3)); // Node itself not expanded
    }

    #[test]
    fn test_out_of_bounds() {
        let mut state = TreeViewState::new(5);

        // Should not panic
        state.set_selected(100, true);
        state.set_expanded(100, true);

        assert!(!state.is_selected(100));
        assert!(!state.is_expanded(100));
        assert_eq!(state.toggle_expanded(100), None);
    }
}
