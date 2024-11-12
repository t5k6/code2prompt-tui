pub mod common;
pub mod domain;

/// Application name used for config/cache directory names. Pinned as a
/// literal (not `env!("CARGO_PKG_NAME")`) so the workspace split does not
/// rename user-visible paths (`.code2prompt-tui/`, config dirs).
pub const APP_NAME: &str = "code2prompt-tui";
