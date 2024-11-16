use serde::{Deserialize, Serialize};

use crate::common::HashMap;
use crate::domain::model::FileSortMethod;
use crate::domain::token::TokenizerChoice;

#[derive(Default, Serialize, Deserialize, Debug, Clone)]
pub struct TemplateConfig {
    pub defaults: Option<HashMap<String, String>>,
}

/// A UI-agnostic representation of GUI-specific settings that can be persisted.
/// This decouples the engine's config file format from any specific TUI implementation.
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq, Eq)]
pub struct GuiSettings {
    pub line_numbers: bool,
    pub hidden: bool,
    pub follow_symlinks: bool,
    pub no_codeblock: bool,
    pub tokenizer: TokenizerChoice,
    #[serde(default)]
    pub include_source_tree: bool,
    #[serde(default)]
    pub sort_method: FileSortMethod,
}

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct GuiSection {
    #[serde(default)]
    pub settings: GuiSettings,
}

/// Represents the structure of the `config.toml` file.
/// All fields are optional, so users only need to specify what they want to override.
#[derive(Default, Serialize, Deserialize, Debug, Clone)]
pub struct ConfigFile {
    pub exclude: Option<Vec<String>>,
    pub tokenizer: Option<TokenizerChoice>,
    pub no_codeblock: Option<bool>,
    pub line_numbers: Option<bool>,
    pub no_default_excludes: Option<bool>,
    #[serde(default)]
    // Ensures that if the `template` key is missing, it uses `TemplateConfig::default()`
    pub template: TemplateConfig,
    #[serde(default)]
    pub gui: GuiSection,
    pub include_source_tree: Option<bool>,
}
