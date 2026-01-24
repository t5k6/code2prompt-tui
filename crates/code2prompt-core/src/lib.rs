pub mod common;
pub mod domain;
pub mod core;
pub mod engine;

/// Application name used for config/cache directory names. Pinned as a
/// literal (not `env!("CARGO_PKG_NAME")`) so the workspace split does not
/// rename user-visible paths (`.code2prompt-tui/`, config dirs).
pub const APP_NAME: &str = "code2prompt-tui";

pub use crate::domain::{
    config::{Code2PromptConfig, Code2PromptConfigBuilder},
    token::TokenizerChoice,
};

#[cfg(feature = "token_map")]
pub use domain::token::count_tokens;

pub use engine::renderer::TemplateContext;
