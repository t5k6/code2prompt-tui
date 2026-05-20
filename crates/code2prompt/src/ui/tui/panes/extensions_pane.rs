use crate::ui::tui::input::AppCommand;
use crate::ui::tui::panes::PaneController;
use std::collections::HashSet;

#[derive(Debug)]
pub struct ExtensionsPane {
    pub items: Vec<(String, usize)>,
    pub selected: Vec<bool>,
    pub cursor: usize,
    pub filter: String,
    pub selected_count: usize,
    pub filtered_indices: Vec<usize>,
    /// Stores tokens from files that are selected in the directory tree
    pub selected_tokens: Vec<usize>,
}

// --- Public API ---
impl ExtensionsPane {
    /// Creates a new extensions pane.
    pub(crate) fn new(
        mut items: Vec<(String, usize)>,
        initial_selection_keys: Option<&[String]>,
    ) -> Self {
        items.sort_by(|a, b| code2prompt_core::common::cmp_name_ci(&a.0, &b.0));
        let item_count = items.len();

        let selected = if let Some(keys) = initial_selection_keys {
            let key_set: HashSet<_> = keys.iter().map(|s| s.as_str()).collect();
            items
                .iter()
                .map(|item| key_set.contains(item.0.as_str()))
                .collect()
        } else {
            vec![true; item_count]
        };

        let selected_count = selected.iter().filter(|&&s| s).count();

        Self {
            items,
            selected,
            cursor: 0,
            filter: String::new(),
            selected_count,
            filtered_indices: (0..item_count).collect(),
            selected_tokens: vec![0; item_count],
        }
    }

    pub(crate) fn update_counts(&mut self) {
        self.selected_count = self.selected.iter().filter(|&&s| s).count();
    }

    /// Update the filtered view based on the search string
    pub(crate) fn apply_filter(&mut self) {
        let old_cursor_item_id = self.filtered_indices.get(self.cursor).copied();

        if self.filter.is_empty() {
            self.filtered_indices = (0..self.items.len()).collect();
        } else {
            let f = self.filter.as_bytes();
            self.filtered_indices = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| {
                    let s = item.0.as_bytes();
                    find_substring_case_insensitive(s, f)
                })
                .map(|(i, _)| i)
                .collect();
        }

        if let Some(old_id) = old_cursor_item_id {
            self.cursor = self
                .filtered_indices
                .iter()
                .position(|&i| i == old_id)
                .unwrap_or(0);
        } else {
            self.cursor = 0;
        }
    }
}

// --- Navigation and Selection Methods ---
impl ExtensionsPane {
    pub(crate) fn toggle_current_selection(&mut self) -> bool {
        if let Some(real_index) = self.filtered_indices.get(self.cursor).copied() {
            let was_selected = self.selected[real_index];
            self.selected[real_index] = !was_selected;
            self.update_counts();
            return true;
        }
        false
    }

    pub(crate) fn select_all(&mut self) -> bool {
        let mut changed = false;
        for &idx in &self.filtered_indices {
            if !self.selected[idx] {
                self.selected[idx] = true;
                changed = true;
            }
        }
        if changed {
            self.update_counts();
        }
        changed
    }

    pub(crate) fn deselect_all(&mut self) -> bool {
        let mut changed = false;
        for &idx in &self.filtered_indices {
            if self.selected[idx] {
                self.selected[idx] = false;
                changed = true;
            }
        }
        if changed {
            self.update_counts();
        }
        changed
    }

    pub(crate) fn invert_selection(&mut self) -> bool {
        if self.filtered_indices.is_empty() {
            return false;
        }
        for &idx in &self.filtered_indices {
            self.selected[idx] = !self.selected[idx];
        }
        self.update_counts();
        true
    }
}

fn find_substring_case_insensitive(hay: &[u8], pat: &[u8]) -> bool {
    if pat.is_empty() {
        return true;
    }
    hay.windows(pat.len()).any(|w| w.eq_ignore_ascii_case(pat))
}

impl PaneController for ExtensionsPane {
    fn len(&self) -> usize {
        self.filtered_indices.len()
    }

    fn handle_command(
        &mut self,
        cmd: &AppCommand,
        _arena: &mut code2prompt_core::core::arena::Arena,
        _view_state: &mut crate::ui::tui::state::TreeViewState,
    ) -> bool {
        use crate::ui::tui::input::SelectionCommand;
        match cmd {
            AppCommand::NextItem | AppCommand::ScrollDown => {
                <Self as PaneController>::next(self);
                false
            }
            AppCommand::PreviousItem | AppCommand::ScrollUp => {
                <Self as PaneController>::previous(self);
                false
            }
            AppCommand::ToggleSelection => self.toggle_current_selection(),
            AppCommand::Selection(sel_cmd) => match sel_cmd {
                SelectionCommand::SelectAll => self.select_all(),
                SelectionCommand::DeselectAll => self.deselect_all(),
                SelectionCommand::InvertSelection => self.invert_selection(),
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
