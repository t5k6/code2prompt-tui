use super::state::{AppMode, Pane};
use code2prompt_core::common::HashMap as FxHashMap;
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseEvent, MouseEventKind};
use std::sync::LazyLock;

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum AppCommand {
    Quit,
    Confirm,
    NextItem,
    PreviousItem,
    ToggleSelection,
    SwitchPane,
    EnterFilterMode,
    ExitFilterMode,
    CancelFilterMode,
    FilterChar(char),
    FilterBackspace,
    EnterSettingsMode,
    Tree(TreeCommand),
    Selection(SelectionCommand),
    Settings(SettingsCommand),
    ScrollUp,
    ScrollDown,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum SelectionCommand {
    SelectAll,
    DeselectAll,
    InvertSelection,
    SwitchToTree,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TreeCommand {
    ToggleExpand,
    CollapseOrMoveToParent,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum SettingsCommand {
    Next,
    Previous,
    CycleNext,
    CyclePrevious,
    Confirm,
    Cancel,
}

/// Flat 4-tuple binding table: (mode, pane, key, command).
/// Using tuples instead of struct literals saves ~70% of the source lines.
type BindingEntry = (AppMode, Option<Pane>, KeyCode, AppCommand);

/// All keybindings defined declaratively.
/// `FilterChar(c)` / `FilterBackspace` are handled dynamically in `map_key_event`,
/// and mouse events are handled separately in `map_mouse_event`.
const BINDING_TABLE: &[BindingEntry] = &[
    // --- Normal Mode - Global ---
    (AppMode::Normal, None, KeyCode::Char('q'), AppCommand::Quit),
    (AppMode::Normal, None, KeyCode::Esc, AppCommand::Quit),
    (AppMode::Normal, None, KeyCode::Enter, AppCommand::Confirm),
    (AppMode::Normal, None, KeyCode::Tab, AppCommand::SwitchPane),
    (
        AppMode::Normal,
        None,
        KeyCode::Char('s'),
        AppCommand::EnterSettingsMode,
    ),
    (
        AppMode::Normal,
        None,
        KeyCode::Char('j'),
        AppCommand::NextItem,
    ),
    (AppMode::Normal, None, KeyCode::Down, AppCommand::NextItem),
    (
        AppMode::Normal,
        None,
        KeyCode::Char('k'),
        AppCommand::PreviousItem,
    ),
    (AppMode::Normal, None, KeyCode::Up, AppCommand::PreviousItem),
    (
        AppMode::Normal,
        None,
        KeyCode::Char(' '),
        AppCommand::ToggleSelection,
    ),
    // --- Normal Mode - Pane-specific ---
    (
        AppMode::Normal,
        Some(Pane::Extensions),
        KeyCode::Char('/'),
        AppCommand::EnterFilterMode,
    ),
    (
        AppMode::Normal,
        None,
        KeyCode::Char('a'),
        AppCommand::Selection(SelectionCommand::SelectAll),
    ),
    (
        AppMode::Normal,
        None,
        KeyCode::Char('n'),
        AppCommand::Selection(SelectionCommand::DeselectAll),
    ),
    (
        AppMode::Normal,
        None,
        KeyCode::Char('i'),
        AppCommand::Selection(SelectionCommand::InvertSelection),
    ),
    (
        AppMode::Normal,
        Some(Pane::Extensions),
        KeyCode::Right,
        AppCommand::Selection(SelectionCommand::SwitchToTree),
    ),
    (
        AppMode::Normal,
        Some(Pane::Extensions),
        KeyCode::Char('l'),
        AppCommand::Selection(SelectionCommand::SwitchToTree),
    ),
    (
        AppMode::Normal,
        Some(Pane::Directories),
        KeyCode::Right,
        AppCommand::Tree(TreeCommand::ToggleExpand),
    ),
    (
        AppMode::Normal,
        Some(Pane::Directories),
        KeyCode::Char('l'),
        AppCommand::Tree(TreeCommand::ToggleExpand),
    ),
    (
        AppMode::Normal,
        Some(Pane::Directories),
        KeyCode::Left,
        AppCommand::Tree(TreeCommand::CollapseOrMoveToParent),
    ),
    (
        AppMode::Normal,
        Some(Pane::Directories),
        KeyCode::Char('h'),
        AppCommand::Tree(TreeCommand::CollapseOrMoveToParent),
    ),
    // --- Filtering Mode ---
    (
        AppMode::Filtering,
        None,
        KeyCode::Esc,
        AppCommand::CancelFilterMode,
    ),
    (
        AppMode::Filtering,
        None,
        KeyCode::Enter,
        AppCommand::ExitFilterMode,
    ),
    (
        AppMode::Filtering,
        None,
        KeyCode::Up,
        AppCommand::PreviousItem,
    ),
    (
        AppMode::Filtering,
        None,
        KeyCode::Down,
        AppCommand::NextItem,
    ),
    // --- Settings Mode ---
    (
        AppMode::Settings,
        None,
        KeyCode::Esc,
        AppCommand::Settings(SettingsCommand::Cancel),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Enter,
        AppCommand::Settings(SettingsCommand::Confirm),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Up,
        AppCommand::Settings(SettingsCommand::Previous),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Char('k'),
        AppCommand::Settings(SettingsCommand::Previous),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Down,
        AppCommand::Settings(SettingsCommand::Next),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Char('j'),
        AppCommand::Settings(SettingsCommand::Next),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Right,
        AppCommand::Settings(SettingsCommand::CycleNext),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Char('l'),
        AppCommand::Settings(SettingsCommand::CycleNext),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Char(' '),
        AppCommand::Settings(SettingsCommand::CycleNext),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Left,
        AppCommand::Settings(SettingsCommand::CyclePrevious),
    ),
    (
        AppMode::Settings,
        None,
        KeyCode::Char('h'),
        AppCommand::Settings(SettingsCommand::CyclePrevious),
    ),
];

static BINDINGS: LazyLock<FxHashMap<BindingKey, AppCommand>> = LazyLock::new(|| {
    let mut map = FxHashMap::with_capacity_and_hasher(BINDING_TABLE.len(), Default::default());
    for (mode, pane, key, command) in BINDING_TABLE {
        map.insert(
            BindingKey {
                mode: *mode,
                pane: *pane,
                key: *key,
            },
            command.clone(),
        );
    }
    map
});

#[derive(Debug, PartialEq, Eq, Hash, Clone)]
struct BindingKey {
    mode: AppMode,
    pane: Option<Pane>,
    key: KeyCode,
}

pub(super) fn map_event(
    event: &Event,
    app_mode: &AppMode,
    active_pane: &Pane,
) -> Option<AppCommand> {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            map_key_event(key.code, app_mode, active_pane)
        }
        Event::Mouse(mouse_event) => map_mouse_event(mouse_event),
        _ => None,
    }
}

fn map_key_event(key_code: KeyCode, app_mode: &AppMode, active_pane: &Pane) -> Option<AppCommand> {
    // Special handling for dynamic keys
    if *app_mode == AppMode::Filtering {
        return match key_code {
            KeyCode::Char(c) => Some(AppCommand::FilterChar(c)),
            KeyCode::Backspace => Some(AppCommand::FilterBackspace),
            _ => {
                let key = BindingKey {
                    mode: *app_mode,
                    pane: None,
                    key: key_code,
                };
                BINDINGS.get(&key).cloned()
            }
        };
    }

    // Generic lookup - try pane-specific first, then pane-agnostic
    let key_specific = BindingKey {
        mode: *app_mode,
        pane: Some(*active_pane),
        key: key_code,
    };
    if let Some(cmd) = BINDINGS.get(&key_specific) {
        return Some(cmd.clone());
    }

    // Pane-agnostic lookup
    let key_any_pane = BindingKey {
        mode: *app_mode,
        pane: None,
        key: key_code,
    };
    BINDINGS.get(&key_any_pane).cloned()
}

fn map_mouse_event(mouse_event: &MouseEvent) -> Option<AppCommand> {
    match mouse_event.kind {
        MouseEventKind::ScrollUp => Some(AppCommand::ScrollUp),
        MouseEventKind::ScrollDown => Some(AppCommand::ScrollDown),
        // Left clicks are intentionally not mapped: rows are focused with the
        // keyboard, and an unhandled `Click` command used to do nothing anyway.
        _ => None,
    }
}
