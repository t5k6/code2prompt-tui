pub mod app;
pub mod input;
pub mod logic;
pub mod panes;
mod render;
mod settings_catalog;
pub mod state;
mod terminal;
pub mod view;

use anyhow::Result;

use code2prompt_core::core::arena::Arena;
use code2prompt_core::domain::{config, model::LastSelection};
use crate::ui::tui::state::TuiAction;

pub fn select_filters_tui(
    repo_path: &std::path::Path,
    extensions: Vec<(String, usize)>,
    dir_arena: &mut Arena,
    last_selection: Option<LastSelection>,
    initial_config: &config::Code2PromptConfig,
) -> Result<TuiAction> {
    let mut guard = terminal::setup_terminal()?;
    terminal::drain_input_buffer()?;

    // Create App
    let mut app = app::App::new(
        repo_path,
        extensions,
        dir_arena,
        last_selection.as_ref(),
        initial_config,
    );

    // Run Loop
    let action = render::run_event_loop(&mut guard, &mut app)?;

    Ok(action)
}
