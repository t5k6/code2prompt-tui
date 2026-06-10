use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    prelude::*,
    widgets::{Block, Borders, Cell, List, ListItem, Paragraph, Row, Table},
};

use crate::APP_NAME;
use code2prompt_core::core::arena::{Arena, Idx};
use code2prompt_core::engine::config_file::GuiSettings;
use crate::ui::tui::settings_catalog::{DisplayLine, SETTINGS};
use crate::ui::tui::state::{DirStats, Pane};

pub struct ViewModel<'a> {
    pub repo_name: &'a str,
    pub extensions: ExtPaneView<'a>,
    pub directories: DirPaneView<'a>,
    pub dir_stats: &'a [DirStats],
    pub footer: FooterData,
    pub settings_popup: Option<SettingsPopupView<'a>>,
}

pub struct ExtPaneView<'a> {
    pub is_active: bool,
    pub pane: &'a crate::ui::tui::panes::ExtensionsPane,
}

pub struct DirPaneView<'a> {
    pub is_active: bool,
    pub arena: &'a Arena,
    pub visible_nodes: &'a [Idx],
    pub tree_view_state: &'a crate::ui::tui::state::TreeViewState,
}

pub struct SettingsPopupView<'a> {
    pub cursor_pos: usize,
    pub current_settings: &'a GuiSettings,
}

pub struct FooterData {
    pub ext_selected: usize,
    pub ext_total: usize,
    pub total_visible_files: usize,
    pub total_selected_files: usize,
    pub active_pane: Pane,
}

impl<'a> ExtPaneView<'a> {
    pub(super) fn new(is_active: bool, pane: &'a crate::ui::tui::panes::ExtensionsPane) -> Self {
        Self { is_active, pane }
    }
}

impl<'a> DirPaneView<'a> {
    pub(super) fn new(
        is_active: bool,
        arena: &'a Arena,
        visible_nodes: &'a [Idx],
        tree_view_state: &'a crate::ui::tui::state::TreeViewState,
    ) -> Self {
        Self {
            is_active,
            arena,
            visible_nodes,
            tree_view_state,
        }
    }
}

impl<'a> SettingsPopupView<'a> {
    pub(super) fn from_view_and_settings(
        view: &crate::ui::tui::state::ViewState,
        settings: &'a GuiSettings,
    ) -> Option<Self> {
        use crate::ui::tui::state::AppMode;
        if view.mode() == AppMode::Settings {
            Some(Self {
                cursor_pos: view.settings_cursor(),
                current_settings: settings,
            })
        } else {
            None
        }
    }
}

impl FooterData {
    pub(super) fn from_domain(
        domain: &crate::ui::tui::state::DomainState,
        active_pane: Pane,
    ) -> Self {
        Self {
            ext_selected: domain.extensions.selected_count,
            ext_total: domain.extensions.items.len(),
            total_visible_files: domain.total_visible_files,
            total_selected_files: domain.total_selected_files,
            active_pane,
        }
    }
}

impl<'a> ViewModel<'a> {
    pub(super) fn from_domain_and_settings(
        repo_name: &'a str,
        domain: &'a crate::ui::tui::state::DomainState,
        view: &crate::ui::tui::state::ViewState,
        settings: &'a GuiSettings,
    ) -> Self {
        let active_pane = view.active_pane();
        Self {
            repo_name,
            extensions: ExtPaneView::new(active_pane == Pane::Extensions, &domain.extensions),
            directories: DirPaneView::new(
                active_pane == Pane::Directories,
                domain.arena(),
                domain.directories.visible_nodes(),
                &domain.tree_view_state,
            ),
            dir_stats: &domain.dir_stats,
            footer: FooterData::from_domain(domain, active_pane),
            settings_popup: SettingsPopupView::from_view_and_settings(view, settings),
        }
    }
}

//==============================================================================================
// STYLE
//==============================================================================================

pub struct Theme {
    pub active_pane_color: Color,
    pub inactive_pane_color: Color,
    pub highlight_bg: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            active_pane_color: Color::Yellow,
            inactive_pane_color: Color::DarkGray,
            highlight_bg: Color::DarkGray,
        }
    }
}

impl Theme {
    fn active_style(&self) -> Style {
        Style::default().fg(self.active_pane_color)
    }

    fn inactive_style(&self) -> Style {
        Style::default().fg(self.inactive_pane_color)
    }

    /// Creates a `Block` with borders that are styled according to the theme.
    pub fn pane_block<'a>(&self, title: impl Into<Span<'a>>, active: bool) -> Block<'a> {
        let (border_style, title_style) = if active {
            (
                self.active_style(),
                self.active_style().add_modifier(Modifier::BOLD),
            )
        } else {
            // Use inactive style for border, but default color for title
            (
                self.inactive_style(),
                Style::default().add_modifier(Modifier::BOLD),
            )
        };
        let title = title.into().style(title_style);

        Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(title)
    }

    /// Returns the standard `Style` for a highlighted item in a list or table.
    pub fn list_highlight_style(&self) -> Style {
        Style::default()
            .bg(self.highlight_bg)
            .add_modifier(Modifier::BOLD)
    }
}

//==============================================================================================
// LAYOUT
//==============================================================================================

pub(in crate::ui::tui) fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::new(
        Direction::Vertical,
        [
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ],
    )
    .split(r);

    Layout::new(
        Direction::Horizontal,
        [
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ],
    )
    .split(popup_layout[1])[1]
}

//==============================================================================================
// WIDGETS
//==============================================================================================

pub(in crate::ui::tui) mod widgets {
    use super::*; // Make Theme and other items from this file available

    // Large, reusable indentation buffer to avoid per-row String allocations.
    static INDENT_BUFFER: &str = "                                                                                                                                                                                                                                                                ";

    // Styles for the footer
    const FOOTER_KEY_STYLE: Style = Style::new().fg(Color::White).bg(Color::DarkGray);
    const FOOTER_DESC_STYLE: Style = Style::new().fg(Color::DarkGray);

    fn format_compact_token_totals(selected: usize, total: usize) -> String {
        if selected == total {
            code2prompt_core::common::format::display_tokens(
                total,
                code2prompt_core::common::format::TokenFormatStyle::Compact,
            )
            .to_string()
        } else {
            format!(
                "{} ({})",
                code2prompt_core::common::format::display_tokens(
                    selected,
                    code2prompt_core::common::format::TokenFormatStyle::Compact,
                ),
                code2prompt_core::common::format::display_tokens(
                    total,
                    code2prompt_core::common::format::TokenFormatStyle::Compact,
                )
            )
        }
    }

    fn key_action_span(key: &'static str, action: &'static str) -> Vec<Span<'static>> {
        vec![
            Span::raw(" "),
            Span::styled(format!("<{key}>"), FOOTER_KEY_STYLE),
            Span::styled(format!(" {action}"), FOOTER_DESC_STYLE),
            Span::raw(" "),
        ]
    }

    pub(in crate::ui::tui) fn settings_popup_widget<'a>(
        theme: &Theme,
        settings_cursor: usize,
        current_settings: &'a GuiSettings,
    ) -> List<'a> {
        let items: Vec<_> = SETTINGS
            .iter()
            .enumerate()
            .map(|(i, setting)| {
                let is_selected = settings_cursor == i;
                let display_data = (setting.display_fn)(current_settings);

                let line = match display_data {
                    DisplayLine::Toggle { label, enabled } => {
                        let mark = if enabled { "[x]" } else { "[ ]" };
                        Line::from_iter([Span::raw(mark), Span::raw(" "), Span::raw(label)])
                    }
                    DisplayLine::Cycle { label, value } => {
                        let value_style = if is_selected {
                            Style::default()
                                .fg(theme.active_pane_color)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default()
                        };
                        let padding_spaces = 25usize.saturating_sub(label.len() + 2);
                        let spaces = if padding_spaces > 0 {
                            &INDENT_BUFFER[..padding_spaces]
                        } else {
                            ""
                        };
                        Line::from_iter([
                            Span::raw(label),
                            Span::raw(": "),
                            Span::raw(spaces),
                            Span::raw("< "),
                            Span::styled(value, value_style),
                            Span::raw(" >"),
                        ])
                    }
                };
                ListItem::new(line)
            })
            .collect();

        List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Settings (Enter to Apply, Esc to Cancel) "),
            )
            .highlight_symbol(">> ")
            .highlight_style(theme.list_highlight_style())
    }

    pub(in crate::ui::tui) fn extensions_list_widget<'a>(
        theme: &Theme,
        view: &ExtPaneView<'a>,
    ) -> List<'a> {
        let block = theme.pane_block(" File Types ", view.is_active);

        // Render immediate
        let items: Vec<ListItem> = view
            .pane
            .filtered_indices
            .iter()
            .filter_map(|&idx| {
                let item = view.pane.items.get(idx)?;
                let (ext, total_tokens) = item;
                let is_selected = *view.pane.selected.get(idx)?;
                let selected_tokens = *view.pane.selected_tokens.get(idx)?;

                let mark = if is_selected { "●" } else { "○" };

                // Format tokens: show "Selected (Total)" if different, otherwise just "Total"
                let tokens_str = format_compact_token_totals(selected_tokens, *total_tokens);

                // Format directly into ListItem - increased width for tokens
                Some(ListItem::new(format!("{mark} {ext:<8} {tokens_str:>14}")))
            })
            .collect();

        List::new(items)
            .block(block)
            .highlight_style(theme.list_highlight_style())
            .highlight_symbol(">> ")
    }

    // --- Immediate Mode Directory Widget ---
    pub(in crate::ui::tui) fn directory_table_widget<'a>(
        theme: &Theme,
        view: &DirPaneView<'a>,
        dir_stats: &'a [crate::ui::tui::state::DirStats],
    ) -> Table<'a> {
        // Iterate visible nodes and construct rows on-the-fly
        let rows: Vec<Row> = view
            .visible_nodes
            .iter()
            .filter_map(|&idx| {
                // Safety: If node is missing from arena, skip row instead of crashing
                let node = view.arena.get(idx)?;

                // Formatting Logic
                let needed = (node.depth as usize) * 2;
                // Safety: Handle indentation overflow (The INDENT_BUFFER hack)
                let indent = if needed < INDENT_BUFFER.len() {
                    &INDENT_BUFFER[..needed]
                } else {
                    // Fallback for extremely deep trees to prevent panic
                    INDENT_BUFFER
                };

                // Query expansion state from TreeViewState instead of Arena
                let tri = if node.is_dir() {
                    if view.tree_view_state.is_expanded(idx) {
                        "▼"
                    } else {
                        "▶"
                    }
                } else {
                    " "
                };

                // Query selection state from TreeViewState instead of Arena
                let tick = match (
                    view.tree_view_state.is_selected(idx),
                    view.tree_view_state.has_partial_selection(idx),
                ) {
                    (true, _) => "●",
                    (false, true) => "◐",
                    _ => "○",
                };

                let name_line = Line::from_iter([
                    Span::raw(indent),
                    Span::raw(tri),
                    Span::raw(" "),
                    Span::raw(tick),
                    Span::raw(" "),
                    Span::raw(&*node.name),
                ]);

                // Calculate display strings for Files and Tokens columns
                let (files_str, tokens_str, is_zero) = if node.is_dir() {
                    // Get stats from dir_stats instead of DirData
                    if let Some(stats) = dir_stats.get(idx) {
                        let sel = stats.visible_tokens;
                        let tot = node.total_tokens;

                        let t_str = format_compact_token_totals(sel, tot);

                        (
                            stats.visible_files.to_string(),
                            t_str,
                            stats.visible_files == 0,
                        )
                    } else {
                        // Fallback if stats not found
                        ("0".to_string(), "0".to_string(), true)
                    }
                } else {
                    // It is a file
                    (
                        "1".to_string(),
                        code2prompt_core::common::format::display_tokens(
                            node.token_count(),
                            code2prompt_core::common::format::TokenFormatStyle::Compact,
                        )
                        .to_string(),
                        false,
                    )
                };

                let common_style = if is_zero {
                    Style::default().fg(Color::DarkGray)
                } else {
                    Style::default()
                };

                Some(Row::new(vec![
                    Cell::from(name_line),
                    Cell::from(files_str).style(common_style),
                    Cell::from(tokens_str).style(common_style),
                ]))
            })
            .collect();

        let widths = [
            Constraint::Percentage(70),
            Constraint::Length(7),
            Constraint::Length(16),
        ];
        let block = theme.pane_block(" Files & Folders ", view.is_active);

        Table::new(rows, widths)
            .header(
                Row::new(vec!["Name", "Files", "Tokens"]).style(
                    Style::default()
                        .fg(theme.active_pane_color)
                        .add_modifier(Modifier::BOLD),
                ),
            )
            .block(block)
            .row_highlight_style(theme.list_highlight_style())
            .highlight_symbol(">> ")
    }

    pub(in crate::ui::tui) fn header_widget<'a>(view: &'a ViewModel) -> Paragraph<'a> {
        Paragraph::new(format!("{} ▸ {}", APP_NAME, view.repo_name))
            .style(Style::default().add_modifier(Modifier::BOLD))
    }

    pub(in crate::ui::tui) fn normal_mode_footer_left<'a>(
        view: &ViewModel<'a>,
        _theme: &Theme,
    ) -> Line<'static> {
        let mut spans = Vec::new();
        match view.footer.active_pane {
            Pane::Extensions => {
                spans.extend(key_action_span("Space", "Toggle"));
                spans.extend(key_action_span("A/N/I", "Select"));
                spans.extend(key_action_span("L/→", "Dirs"));
                spans.extend(key_action_span("/", "Filter"));
            }
            Pane::Directories => {
                spans.extend(key_action_span("Space", "Toggle"));
                spans.extend(key_action_span("H/←", "Parent"));
                spans.extend(key_action_span("L/→", "Expand"));
            }
        }
        spans.extend(key_action_span("S", "Settings"));
        spans.extend(key_action_span("Q", "Quit"));
        Line::from(spans)
    }

    pub(in crate::ui::tui) fn normal_mode_footer_right<'a>(
        view: &ViewModel<'a>,
        theme: &Theme,
    ) -> Line<'static> {
        let active_style = Style::default()
            .fg(Color::Black)
            .bg(theme.active_pane_color);
        let inactive_style = Style::default().fg(theme.inactive_pane_color);

        let (ext_style, dir_style) = match view.footer.active_pane {
            Pane::Extensions => (active_style, inactive_style),
            Pane::Directories => (inactive_style, active_style),
        };

        let ext_count = view.footer.ext_selected;
        let ext_total = view.footer.ext_total;
        let total_selected_files = view.footer.total_selected_files;
        let total_visible_files = view.footer.total_visible_files;

        Line::from_iter([
            Span::styled(format!("Ext: {ext_count}/{ext_total} "), ext_style),
            Span::styled(
                format!("Vis: {total_visible_files} | Sel: {total_selected_files} "),
                dir_style,
            ),
        ])
    }
}
