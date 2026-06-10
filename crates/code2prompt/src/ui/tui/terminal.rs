use anyhow::Result;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};
use std::io::{Stdout, stdout};
use std::time::Duration;

// This struct is the "Guard". It WRAPS the terminal.
pub(super) struct TerminalGuard(pub(super) Terminal<CrosstermBackend<Stdout>>);

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if let Err(e) = restore_terminal(&mut self.0) {
            // Write directly to stderr as logging may not be available on panic.
            eprintln!("\n[ERROR] Failed to restore terminal state: {}", e);
            #[cfg(feature = "logging")]
            tracing::error!("Failed to restore terminal state: {}", e);
        }
    }
}

// This function SETS UP the terminal, but it should return the GUARD, not the raw terminal.
pub(super) fn setup_terminal() -> Result<TerminalGuard> {
    let mut stdout = stdout();
    enable_raw_mode()?;
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    // Wrap the created terminal in our guard struct and return it.
    Ok(TerminalGuard(terminal))
}

pub(super) fn drain_input_buffer() -> Result<()> {
    while event::poll(Duration::from_millis(0))? {
        let _ = event::read()?;
    }
    Ok(())
}

// This function is private to the module, as it's only called by Drop.
fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}
