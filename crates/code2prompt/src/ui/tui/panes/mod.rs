pub mod extensions_pane;
pub mod tree_pane;

pub use extensions_pane::ExtensionsPane;
pub use tree_pane::TreePane;

use code2prompt_core::core::arena::Arena;
use crate::ui::tui::input::AppCommand;

pub trait PaneController {
    /// Handles a command and returns true if a recalculation is needed.
    fn handle_command(
        &mut self,
        cmd: &AppCommand,
        arena: &mut Arena,
        view_state: &mut crate::ui::tui::state::TreeViewState,
    ) -> bool;
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn get_cursor(&self) -> usize;
    fn set_cursor(&mut self, cursor: usize);

    fn next(&mut self) {
        let len = self.len();
        let cursor = self.get_cursor();
        self.set_cursor(if len == 0 { 0 } else { (cursor + 1) % len });
    }

    fn previous(&mut self) {
        let len = self.len();
        let cursor = self.get_cursor();
        self.set_cursor(if len == 0 {
            0
        } else {
            (cursor + len - 1) % len
        });
    }
}
