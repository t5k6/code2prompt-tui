#[cfg(feature = "tui")]
use code2prompt::ui::tui::{
    app::App,
    input,
    state::{AppMode, TuiAction},
};

#[cfg(feature = "tui")]
#[test]
fn test_mode_switching_and_settings_interaction() {
    use code2prompt_core::core::arena::{Arena, FileData};
    use std::path::PathBuf;

    // Setup minimal test data
    let extensions = vec![("rs".to_string(), 100), ("py".to_string(), 50)];

    // Create a simple arena with test files
    let root_path = PathBuf::from("/tmp/test");
    let mut arena = Arena::new(root_path.clone());

    let file_data = FileData {
        extension: Some("rs".to_string()),
        size: 1024,
        mtime: None,
        token_count: Some(100),
        code: None,
    };
    arena.add_file(std::path::Path::new("test.rs"), file_data);
    arena.aggregate_stats();

    let initial_config = code2prompt_core::domain::config::Code2PromptConfig {
        path: root_path,
        line_numbers: false,
        hidden: false,
        follow_symlinks: true,
        no_codeblock: false,
        tokenizer: code2prompt_core::domain::token::TokenizerChoice::Cl100k,
        ..Default::default()
    };

    let mut app = App::new(
        std::path::Path::new("/tmp/test"),
        extensions,
        &mut arena,
        None,
        &initial_config,
    );

    // 1. Enter settings
    app.update(input::AppCommand::EnterSettingsMode);
    assert_eq!(app.view.mode(), AppMode::Settings);
    assert_eq!(app.view.settings_cursor(), 0);

    // 2. Cycle a setting (e.g., line numbers)
    let initial_line_numbers = app.settings.line_numbers;
    app.update(input::AppCommand::Settings(
        input::SettingsCommand::CycleNext,
    ));
    assert_ne!(app.settings.line_numbers, initial_line_numbers);

    // 3. Cancel settings
    app.update(input::AppCommand::Settings(input::SettingsCommand::Cancel));
    assert_eq!(app.view.mode(), AppMode::Normal);
    assert_eq!(
        app.settings.line_numbers, initial_line_numbers,
        "Settings should revert on cancel"
    );

    // 4. Enter and Confirm a setting change
    app.update(input::AppCommand::EnterSettingsMode);
    app.update(input::AppCommand::Settings(
        input::SettingsCommand::CycleNext,
    )); // Toggle line numbers again
    let action = app.update(input::AppCommand::Settings(input::SettingsCommand::Confirm));

    // Assert that the action to rescan was returned
    assert!(matches!(action, Some(TuiAction::RescanWithConfig { .. })));
}
