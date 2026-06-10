use anyhow::Result;
use crossterm::event;
use ratatui::{prelude::*, widgets::*};

use super::{
    app::App,
    input,
    state::{TuiAction, ViewState},
    terminal::TerminalGuard,
    view::{Theme, ViewModel, centered_rect, widgets},
};

const SETTINGS_POPUP_WIDTH_PERCENT: u16 = 60;
const SETTINGS_POPUP_HEIGHT_PERCENT: u16 = 40;
const FOOTER_STATUS_WIDTH: u16 = 40;

pub(super) fn run_event_loop(guard: &mut TerminalGuard, app: &mut App) -> Result<TuiAction> {
    // Initial draw
    let view_model =
        ViewModel::from_domain_and_settings(&app.repo_name, &app.domain, &app.view, &app.settings);
    guard
        .0
        .draw(|f| draw(f, &view_model, &mut app.view, &app.theme))?;

    loop {
        // Block until an event occurs
        let raw_event = event::read()?;

        if let Some(command) =
            input::map_event(&raw_event, &app.view.mode(), &app.view.active_pane())
            && let Some(action) = app.update(command)
        {
            return Ok(action);
        }

        // Draw again only after state has been updated
        let view_model = ViewModel::from_domain_and_settings(
            &app.repo_name,
            &app.domain,
            &app.view,
            &app.settings,
        );
        guard
            .0
            .draw(|f| draw(f, &view_model, &mut app.view, &app.theme))?;
    }
}

fn draw(f: &mut Frame, view: &ViewModel, view_state: &mut ViewState, theme: &Theme) {
    // --- Main Vertical Layout ---
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Header
            Constraint::Min(0),    // Content
            Constraint::Length(1), // Footer
        ])
        .split(f.area());

    // --- Render Header ---
    f.render_widget(widgets::header_widget(view), chunks[0]);

    // --- Footer Layout Fix ---
    let footer_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),                      // Left: keybinds
            Constraint::Length(FOOTER_STATUS_WIDTH), // Right: status (adjust width as needed)
        ])
        .split(chunks[2]);

    // Left side: keybinds
    f.render_widget(
        Paragraph::new(widgets::normal_mode_footer_left(view, theme)),
        footer_chunks[0],
    );

    // Right side: status
    f.render_widget(
        Paragraph::new(widgets::normal_mode_footer_right(view, theme)).alignment(Alignment::Right),
        footer_chunks[1],
    );

    // --- Create the Horizontal Layout for the Content Area ---
    let content_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
        .split(chunks[1]);

    // --- Render Stateful Panes ---

    let ext_widget = widgets::extensions_list_widget(theme, &view.extensions);

    f.render_stateful_widget(
        ext_widget,
        content_chunks[0],
        view_state.ext_list_state_mut(),
    );

    let dir_widget = widgets::directory_table_widget(theme, &view.directories, view.dir_stats);
    f.render_stateful_widget(
        dir_widget,
        content_chunks[1],
        view_state.dir_tree_state_mut(),
    );

    // --- Render Popups Over Everything Else ---
    if let Some(popup_view) = &view.settings_popup {
        let list = widgets::settings_popup_widget(
            theme,
            popup_view.cursor_pos,
            popup_view.current_settings,
        );
        let area = centered_rect(
            SETTINGS_POPUP_WIDTH_PERCENT,
            SETTINGS_POPUP_HEIGHT_PERCENT,
            f.area(),
        );
        f.render_widget(Clear, area);

        f.render_stateful_widget(list, area, view_state.settings_state_mut());
    }
}
