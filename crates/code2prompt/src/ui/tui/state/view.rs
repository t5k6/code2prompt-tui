use code2prompt_core::engine::config_file::GuiSettings;
use code2prompt_core::engine::visibility::VisibilityMask;
use ratatui::widgets::{ListState, TableState};

use std::path::PathBuf;

// The state of the UI itself
pub struct ViewState {
    active_pane: Pane,
    mode: AppMode,
    settings_cursor: usize,
    ext_list_state: ListState,
    dir_tree_state: TableState,
    settings_state: ListState,
}

impl ViewState {
    pub fn new(initial_pane: Pane) -> Self {
        Self {
            active_pane: initial_pane,
            mode: AppMode::Normal,
            settings_cursor: 0,
            ext_list_state: ListState::default(),
            dir_tree_state: TableState::default(),
            settings_state: ListState::default(),
        }
    }
    // --- Getters for rendering and logic ---
    pub fn mode(&self) -> AppMode {
        self.mode
    }
    pub fn active_pane(&self) -> Pane {
        self.active_pane
    }
    pub fn settings_cursor(&self) -> usize {
        self.settings_cursor
    }

    // --- Mutable accessors needed for rendering ---
    pub fn ext_list_state_mut(&mut self) -> &mut ListState {
        &mut self.ext_list_state
    }
    pub fn dir_tree_state_mut(&mut self) -> &mut TableState {
        &mut self.dir_tree_state
    }
    pub fn settings_state_mut(&mut self) -> &mut ListState {
        &mut self.settings_state
    }

    // --- Setters that enforce invariants ---
    pub fn set_mode(&mut self, mode: AppMode) {
        self.mode = mode;
    }
    pub fn set_active_pane(&mut self, pane: Pane) {
        self.active_pane = pane;
    }

    pub fn select_ext_item(&mut self, index: usize) {
        self.ext_list_state.select(Some(index));
    }

    pub fn select_dir_item(&mut self, index: usize) {
        self.dir_tree_state.select(Some(index));
    }

    pub fn select_setting_item(&mut self, index: usize) {
        self.settings_cursor = index;
        self.settings_state.select(Some(index));
    }

    pub fn next_setting(&mut self, count: usize) {
        let new_index = if count == 0 {
            0
        } else {
            (self.settings_cursor + 1) % count
        };
        self.select_setting_item(new_index);
    }

    pub fn prev_setting(&mut self, count: usize) {
        let new_index = if count == 0 {
            0
        } else {
            (self.settings_cursor + count - 1) % count
        };
        self.select_setting_item(new_index);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum TuiAction {
    Confirm {
        exts: Vec<String>,
        visibility_mask: VisibilityMask,
        paths_for_cache: Vec<PathBuf>,
    },
    Cancel,
    RescanWithConfig {
        settings: GuiSettings,
        show_msg: bool,
    },
}

#[derive(PartialEq, Eq, Hash, Clone, Copy, Debug)]
pub enum Pane {
    Extensions,
    Directories,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppMode {
    Normal,
    Filtering,
    Settings,
}
