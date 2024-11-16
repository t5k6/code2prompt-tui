use std::fmt;
use std::path::PathBuf;

use clap::ValueEnum;
use derive_builder::Builder;
use glob::Pattern;
use serde::Serialize;

use crate::domain::file_processor::FileProcessorsConfig;
use crate::domain::model::FileSortMethod;
use crate::domain::token::TokenizerChoice;

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq, Default)]
pub enum OutputFormat {
    #[default]
    Markdown,
    Json,
    Xml,
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputFormat::Markdown => write!(f, "markdown"),
            OutputFormat::Json => write!(f, "json"),
            OutputFormat::Xml => write!(f, "xml"),
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq, Default)]
pub enum TokenFormat {
    #[default]
    Format,
    Raw,
}

impl std::fmt::Display for TokenFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenFormat::Format => write!(f, "format"),
            TokenFormat::Raw => write!(f, "raw"),
        }
    }
}

fn serialize_patterns<S>(patterns: &[Pattern], serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    let s: Vec<&str> = patterns.iter().map(|p| p.as_str()).collect();
    s.serialize(serializer)
}

#[derive(Debug)]
pub enum ConfigError {
    Builder(Code2PromptConfigBuilderError),
    Validation(String),
    Glob(glob::PatternError),
}

impl From<Code2PromptConfigBuilderError> for ConfigError {
    fn from(err: Code2PromptConfigBuilderError) -> Self {
        ConfigError::Builder(err)
    }
}

impl From<glob::PatternError> for ConfigError {
    fn from(err: glob::PatternError) -> Self {
        ConfigError::Glob(err)
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Builder(e) => write!(f, "Builder error: {}", e),
            ConfigError::Validation(s) => write!(f, "Validation error: {}", s),
            ConfigError::Glob(e) => write!(f, "Glob pattern error: {}", e),
        }
    }
}
impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, Builder, Serialize, Default)]
#[builder(setter(into), build_fn(name = "build_internal"))]
pub struct Code2PromptConfig {
    #[builder(default = "PathBuf::from(\".\")")]
    pub path: PathBuf,

    #[serde(serialize_with = "serialize_patterns")]
    #[builder(default)]
    pub include_patterns: Vec<Pattern>,

    #[serde(serialize_with = "serialize_patterns")]
    #[builder(default)]
    pub exclude_patterns: Vec<Pattern>,

    #[builder(default)]
    pub include_priority: bool,
    #[builder(default)]
    pub line_numbers: bool,
    #[builder(default)]
    pub absolute_path: bool,
    #[builder(default)]
    pub full_directory_tree: bool,
    #[builder(default)]
    pub no_codeblock: bool,
    #[builder(default)]
    pub tokenizer: TokenizerChoice,
    #[builder(default)]
    pub token_map_enabled: bool,
    #[builder(default)]
    pub no_ignore: bool,
    #[builder(default)]
    pub hidden: bool,
    #[builder(default)]
    pub follow_symlinks: bool,
    #[builder(default)]
    pub sort: Option<FileSortMethod>,
    #[builder(default)]
    pub cache: bool,

    /// The maximum size of a file in bytes to be processed.
    #[builder(default = "1_048_576")] // 1 MiB default
    pub max_file_size: u64,

    #[builder(default = "true")]
    pub include_source_tree: bool,

    /// Per-format file processor settings (e.g. notebook rendering).
    #[builder(default)]
    pub file_processors: FileProcessorsConfig,
}

impl Code2PromptConfigBuilder {
    pub fn build(&self) -> Result<Code2PromptConfig, ConfigError> {
        let mut config = self.build_internal()?;
        if config.max_file_size == 0 {
            // Apply default if not set. `derive_builder` sets numeric types to 0 by default.
            config.max_file_size = 1_048_576; // 1 MiB
        }
        Ok(config)
    }
}

/// A trait for objects that can update a Code2PromptConfigBuilder.
pub trait ConfigOverride {
    fn apply_to(&self, builder: &mut Code2PromptConfigBuilder);
}

/// 1. ConfigFile Implementation
///
///    Low priority defaults from config.toml
impl ConfigOverride for crate::engine::config_file::ConfigFile {
    fn apply_to(&self, b: &mut Code2PromptConfigBuilder) {
        if let Some(v) = self.line_numbers {
            b.line_numbers(v);
        }
        if let Some(v) = self.no_codeblock {
            b.no_codeblock(v);
        }
        if let Some(v) = self.tokenizer {
            b.tokenizer(v);
        }
        if let Some(v) = self.include_source_tree {
            b.include_source_tree(v);
        }
        // Note: Excludes are handled separately via pattern merging logic
    }
}

/// 2. GuiSettings Implementation
///
///    Runtime overrides from the TUI
impl ConfigOverride for crate::engine::config_file::GuiSettings {
    fn apply_to(&self, b: &mut Code2PromptConfigBuilder) {
        b.line_numbers(self.line_numbers);
        b.hidden(self.hidden);
        b.follow_symlinks(self.follow_symlinks);
        b.no_codeblock(self.no_codeblock);
        b.tokenizer(self.tokenizer);
        b.include_source_tree(self.include_source_tree);
        b.sort(self.sort_method.clone());
    }
}

/// Converts a slice of string patterns into `glob::Pattern`.
pub fn patterns_from_strings(v: &[String]) -> Result<Vec<Pattern>, ConfigError> {
    v.iter()
        .map(|p| Pattern::new(p).map_err(ConfigError::from))
        .collect()
}
