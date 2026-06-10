use super::input::{AppCommand, SelectionCommand, SettingsCommand, TreeCommand};
use super::panes::{ExtensionsPane, PaneController, TreePane, tree_pane::selection};
use super::settings_catalog::SETTINGS;
use super::state::{AppMode, DomainState, Pane, TuiAction, ViewState};
use super::view::Theme;
use code2prompt_core::core::arena::Arena;
use code2prompt_core::domain::model::LastSelection;
use code2prompt_core::engine::config_file::GuiSettings;
use std::collections::HashSet;

/// Restores selection state from cached paths by matching them to arena indices.
/// Uses O(N) direct bit-flipping instead of O(N²) recursive traversal.
fn restore_selection_from_paths(
    arena: &Arena,
    tree_view_state: &mut super::state::TreeViewState,
    cached_paths: &[String],
) {
    let cached_set: HashSet<&str> = cached_paths.iter().map(|s| s.as_str()).collect();

    if cached_set.is_empty() {
        return;
    }

    let mut path_buf = String::new();

    // 1. O(N) Direct Match: Flip exact bits for cached paths
    for idx in 1..arena.len() {
        arena.write_path_to_buf(idx, &mut path_buf);
        if cached_set.contains(path_buf.as_str()) {
            tree_view_state.set_selected(idx, true);
        }
    }

    // 2. O(N) Bottom-Up Pass: Fix all parent partial flags efficiently
    for idx in (1..arena.len()).rev() {
        if let Some(node) = arena.get(idx)
            && node.is_dir()
        {
            let mut any_selected = false;
            let mut all_selected = true;
            let mut has_children = false;

            for child_idx in arena.children(idx) {
                has_children = true;
                if tree_view_state.is_selected(child_idx) {
                    // Fully selected: contributes to both any_selected and all_selected
                    any_selected = true;
                } else if tree_view_state.has_partial_selection(child_idx) {
                    // Partially selected: contributes to any_selected but NOT all_selected
                    any_selected = true;
                    all_selected = false;
                } else {
                    // No selection: breaks all_selected
                    all_selected = false;
                }
            }

            if has_children {
                if all_selected && any_selected {
                    tree_view_state.set_selected(idx, true);
                } else if any_selected {
                    tree_view_state.set_selected(idx, false);
                    tree_view_state.set_partial(idx, true);
                } else {
                    tree_view_state.clear_selection_flags(idx);
                }
            }
        }
    }
}

// --- Core Application State & Data Structures ---

pub struct App<'a> {
    pub domain: DomainState<'a>,
    pub view: ViewState,
    pub repo_name: String,
    pub settings: GuiSettings,
    pub original_settings: Option<GuiSettings>, // Store original settings for cancel
    pub view_needs_sync: bool,
    pub theme: Theme,
}

impl<'a> App<'a> {
    pub fn new(
        repo_path: &std::path::Path,
        extensions: Vec<(String, usize)>,
        arena: &'a mut Arena,
        last_selection: Option<&LastSelection>,
        initial_config: &code2prompt_core::domain::config::Code2PromptConfig,
    ) -> App<'a> {
        let extensions_pane =
            ExtensionsPane::new(extensions, last_selection.map(|s| s.extensions.as_slice()));

        let directories_pane = TreePane::new(last_selection);

        // Initialize TreeViewState early so we can use it for selection
        let mut tree_view_state = super::state::TreeViewState::new(arena.len());

        // Set root node as expanded by default (matches existing behavior)
        if !arena.is_empty() {
            tree_view_state.set_expanded(code2prompt_core::core::arena::ROOT_IDX, true);
        }

        // Restore or initialize selection state
        if let Some(sel) = last_selection {
            // Restore selection from cache by matching paths
            restore_selection_from_paths(arena, &mut tree_view_state, &sel.directories);
        } else {
            // First use: select everything (0 is the index of the virtual root)
            selection::update_descendant_flags(arena, &mut tree_view_state, 0, true);
        }

        let ext_slot_map = extensions_pane
            .items
            .iter()
            .enumerate()
            .map(|(i, (ext, _)): (usize, &(String, usize))| (ext.clone(), (i + 1) as u16))
            .collect();

        let active_pane = if extensions_pane.items.is_empty() && !directories_pane.is_empty(arena) {
            Pane::Directories
        } else {
            Pane::Extensions
        };

        // Get arena length before moving arena into DomainState
        let arena_len = arena.len();

        let domain = DomainState {
            extensions: extensions_pane,
            directories: directories_pane,
            arena,
            total_selected_files: 0,
            total_visible_files: 0,
            needs_recalc: false,
            ext_slot_map,
            post_order_indices: Vec::new(),
            tree_view_state,
            dir_stats: vec![Default::default(); arena_len],
        };

        let view = ViewState::new(active_pane);
        let repo_name = repo_path
            .file_name()
            .unwrap_or(repo_path.as_os_str())
            .to_string_lossy()
            .to_string();

        let settings = GuiSettings {
            line_numbers: initial_config.line_numbers,
            hidden: initial_config.hidden,
            follow_symlinks: initial_config.follow_symlinks,
            no_codeblock: initial_config.no_codeblock,
            tokenizer: initial_config.tokenizer,
            include_source_tree: initial_config.include_source_tree,
            sort_method: initial_config.sort.clone().unwrap_or_default(),
        };

        let mut app = App {
            domain,
            view,
            repo_name,
            settings,
            original_settings: None,
            view_needs_sync: false,
            theme: Theme::default(),
        };

        app.domain.rebuild_traversal_caches();
        app.sync_view_to_model();
        app.run_recalculation();
        app
    }

    pub fn update(&mut self, command: AppCommand) -> Option<TuiAction> {
        // Step 1: Handle global commands that might exit early.
        if let Some(action) = self.handle_global_command(&command) {
            return Some(action);
        }

        // Step 2: Delegate to mode-specific handlers for state mutations.
        let action = match self.view.mode() {
            AppMode::Normal => self.handle_normal_command(&command),
            AppMode::Filtering => self.handle_filtering_command(&command),
            AppMode::Settings => self.handle_settings_command(&command),
        };

        // Step 3: Centralize all side-effects triggered by state changes.
        self.finalize_update();
        action
    }

    fn finalize_update(&mut self) {
        if self.domain.needs_recalc {
            self.run_recalculation();
        }
        if self.view_needs_sync {
            self.sync_view_to_model();
        }
    }

    #[allow(dead_code)]
    fn get_active_pane_mut(&mut self) -> &mut dyn PaneController {
        match self.view.active_pane() {
            Pane::Extensions => &mut self.domain.extensions,
            Pane::Directories => &mut self.domain.directories,
        }
    }

    fn handle_global_command(&self, cmd: &AppCommand) -> Option<TuiAction> {
        match cmd {
            AppCommand::Quit => Some(TuiAction::Cancel),
            AppCommand::Confirm => {
                // 1. Get Selected Extensions
                let exts = crate::ui::tui::logic::get_selected_extensions(&self.domain);

                // 2. Get Selected Paths (for cache history)
                let paths_for_cache = self
                    .domain
                    .directories
                    .get_selected_paths(self.domain.arena, &self.domain.tree_view_state);

                // 3. Compute the effective selection mask from TreeViewState
                let selected_bits = self.domain.tree_view_state.selection_mask();
                let effective_selection =
                    code2prompt_core::engine::visibility::VisibilityMask::compute_effective_selection(
                        self.domain.arena,
                        &selected_bits,
                    );

                // 4. Build active extensions set
                let active_exts: std::collections::HashSet<&str> = self
                    .domain
                    .extensions
                    .items
                    .iter()
                    .zip(&self.domain.extensions.selected)
                    .filter(|((_, _), selected)| **selected)
                    .map(|((ext, _), _)| ext.as_str())
                    .collect();

                // 5. Compute the final visibility mask
                let visibility_mask = code2prompt_core::engine::visibility::VisibilityMask::compute(
                    self.domain.arena,
                    &effective_selection,
                    &active_exts,
                );

                Some(TuiAction::Confirm {
                    exts,
                    visibility_mask,
                    paths_for_cache,
                })
            }
            _ => None,
        }
    }

    fn handle_normal_command(&mut self, cmd: &AppCommand) -> Option<TuiAction> {
        let mut needs_recalc = false;
        match cmd {
            AppCommand::NextItem
            | AppCommand::PreviousItem
            | AppCommand::ScrollUp
            | AppCommand::ScrollDown => {
                // Disjoint borrow of domain fields
                let domain = &mut self.domain;
                let pane: &mut dyn PaneController = match self.view.active_pane() {
                    Pane::Extensions => &mut domain.extensions,
                    Pane::Directories => &mut domain.directories,
                };
                pane.handle_command(cmd, &mut *domain.arena, &mut domain.tree_view_state);
                self.view_needs_sync = true;
            }
            AppCommand::EnterSettingsMode => {
                self.original_settings = Some(self.settings.clone());
                self.view.set_mode(AppMode::Settings);
            }
            AppCommand::SwitchPane => {
                let next_pane = match self.view.active_pane() {
                    Pane::Extensions => Pane::Directories,
                    Pane::Directories => Pane::Extensions,
                };
                self.view.set_active_pane(next_pane);
            }
            AppCommand::Selection(SelectionCommand::SwitchToTree) => {
                self.view.set_active_pane(Pane::Directories)
            }
            AppCommand::EnterFilterMode if self.view.active_pane() == Pane::Extensions => {
                self.view.set_mode(AppMode::Filtering)
            }
            AppCommand::Tree(tree_cmd) if self.view.active_pane() == Pane::Directories => {
                match tree_cmd {
                    TreeCommand::ToggleExpand => {
                        self.domain.directories.toggle_expand(
                            &mut *self.domain.arena,
                            &mut self.domain.tree_view_state,
                        );
                        needs_recalc = true;
                    }
                    TreeCommand::CollapseOrMoveToParent => {
                        if self.domain.directories.collapse_or_move_to_parent(
                            &mut *self.domain.arena,
                            &mut self.domain.tree_view_state,
                        ) {
                            needs_recalc = true;
                        } else {
                            self.view.set_active_pane(Pane::Extensions);
                        }
                    }
                }
            }
            _ => {
                let domain = &mut self.domain;
                let pane: &mut dyn PaneController = match self.view.active_pane() {
                    Pane::Extensions => &mut domain.extensions,
                    Pane::Directories => &mut domain.directories,
                };
                needs_recalc =
                    pane.handle_command(cmd, &mut *domain.arena, &mut domain.tree_view_state);
            }
        }
        if needs_recalc {
            self.invalidate_and_recalc();
        }
        None
    }

    fn handle_filtering_command(&mut self, cmd: &AppCommand) -> Option<TuiAction> {
        match cmd {
            AppCommand::ExitFilterMode => {
                self.view.set_mode(AppMode::Normal);
                self.invalidate_and_recalc();
            }
            AppCommand::CancelFilterMode => {
                self.view.set_mode(AppMode::Normal);
                self.domain.extensions.filter.clear();
                self.domain.extensions.apply_filter();
                self.invalidate_and_recalc();
            }
            AppCommand::FilterChar(c) => {
                self.domain.extensions.filter.push(*c);
                self.domain.extensions.apply_filter();
            }
            AppCommand::FilterBackspace => {
                self.domain.extensions.filter.pop();
                self.domain.extensions.apply_filter();
            }
            AppCommand::NextItem | AppCommand::PreviousItem => {
                if cmd == &AppCommand::NextItem {
                    self.domain.extensions.next()
                } else {
                    self.domain.extensions.previous()
                };
                self.view_needs_sync = true;
            }
            AppCommand::ToggleSelection => self.toggle_extension_selection(),
            _ => {}
        }
        None
    }

    /// Toggles the highlighted extension and recalculates only when it changed.
    fn toggle_extension_selection(&mut self) {
        if self.domain.extensions.toggle_current_selection() {
            self.invalidate_and_recalc();
        }
    }

    fn handle_settings_command(&mut self, cmd: &AppCommand) -> Option<TuiAction> {
        if let AppCommand::Settings(s_cmd) = cmd {
            match s_cmd {
                SettingsCommand::Confirm => {
                    return Some(TuiAction::RescanWithConfig {
                        settings: self.settings.clone(),
                        show_msg: true,
                    });
                }
                SettingsCommand::Cancel => {
                    // Restore original settings if they were stored
                    if let Some(original) = self.original_settings.take() {
                        self.settings = original;
                    }
                    self.view.set_mode(AppMode::Normal);
                }
                SettingsCommand::Next => {
                    self.view.next_setting(SETTINGS.len());
                    self.view_needs_sync = true;
                }
                SettingsCommand::Previous => {
                    self.view.prev_setting(SETTINGS.len());
                    self.view_needs_sync = true;
                }
                SettingsCommand::CycleNext => {
                    if let Some(setting) = SETTINGS.get(self.view.settings_cursor()) {
                        (setting.cycle_next_fn)(&mut self.settings);
                    }
                }
                SettingsCommand::CyclePrevious => {
                    if let Some(setting) = SETTINGS.get(self.view.settings_cursor()) {
                        (setting.cycle_prev_fn)(&mut self.settings);
                    }
                }
            }
        }
        None
    }

    fn sync_view_to_model(&mut self) {
        if !self.view_needs_sync {
            return;
        }
        self.view.select_ext_item(self.domain.extensions.cursor);
        self.view.select_dir_item(self.domain.directories.cursor);
        self.view.select_setting_item(self.view.settings_cursor());
        self.view_needs_sync = false;
    }

    /// This is the central logic for calculating all visible counts and updating
    /// the state of both panes. It's called on init and on any change that
    /// affects token counts.
    fn run_recalculation(&mut self) {
        crate::ui::tui::state::recalc::run_recalculation(&mut self.domain);
        self.domain.needs_recalc = false;
    }

    pub fn invalidate_and_recalc(&mut self) {
        self.domain.needs_recalc = true;
    }
}
