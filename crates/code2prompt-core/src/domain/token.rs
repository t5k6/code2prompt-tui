//! This module encapsulates the logic for counting the tokens in the rendered text.

use anyhow::Result;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

// --- Conditionally compiled imports ---
#[cfg(feature = "token_map")]
use tiktoken_rs::{CoreBPE, bpe_for_tokenizer, tokenizer::Tokenizer};

#[derive(Debug, Clone, Copy, ValueEnum, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "PascalCase")]
pub enum TokenizerChoice {
    /// For GPT-4o, GPT-4 Turbo, and o1 models.
    #[default]
    #[value(alias = "o200k_base")]
    O200kBase,
    /// For ChatGPT models, text-embedding-ada-002.
    Cl100k,
    /// For Code models, text-davinci-002, text-davinci-003.
    #[value(alias = "p50k_base")]
    P50kBase,
    /// For Edit models like text-davinci-edit-001.
    #[value(alias = "p50k_edit")]
    P50kEdit,
    /// For GPT-3 models like davinci.
    #[value(name = "r50k-base", alias = "r50k_base", alias = "gpt2")]
    R50kBase,
}

impl TokenizerChoice {
    pub fn next(&self) -> Self {
        let variants = Self::value_variants();
        let current_pos = variants.iter().position(|v| v == self).unwrap_or(0);
        let next_pos = (current_pos + 1) % variants.len();
        variants[next_pos]
    }

    pub fn previous(&self) -> Self {
        let variants = Self::value_variants();
        let current_pos = variants.iter().position(|v| v == self).unwrap_or(0);
        // Calculate the previous position, wrapping around correctly.
        let prev_pos = (current_pos + variants.len() - 1) % variants.len();
        variants[prev_pos]
    }
}

impl std::fmt::Display for TokenizerChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenizerChoice::O200kBase => write!(f, "o200k_base"),
            TokenizerChoice::Cl100k => write!(f, "cl100k"),
            TokenizerChoice::P50kBase => write!(f, "p50k_base"),
            TokenizerChoice::P50kEdit => write!(f, "p50k_edit"),
            TokenizerChoice::R50kBase => write!(f, "r50k_base"),
        }
    }
}

/// Returns the appropriate tokenizer for the requested encoding.
///
/// `tiktoken-rs` already keeps one lazily-initialised, immutable `CoreBPE`
/// singleton per encoding, so this is a cheap lookup (no metadata lock, no clone).
/// An application-level cache here would only duplicate that work.
///
/// # Arguments
///
/// * `tokenizer_name` - The tokenizer encoding to load.
///
/// # Returns
///
/// * `CoreBPE` - The tokenizer corresponding to the requested encoding.
#[cfg(feature = "token_map")]
pub fn get_tokenizer(tokenizer_name: TokenizerChoice) -> Result<&'static CoreBPE> {
    let tokenizer_enum = match tokenizer_name {
        TokenizerChoice::O200kBase => Tokenizer::O200kBase,
        TokenizerChoice::Cl100k => Tokenizer::Cl100kBase,
        TokenizerChoice::P50kBase => Tokenizer::P50kBase,
        TokenizerChoice::P50kEdit => Tokenizer::P50kEdit,
        TokenizerChoice::R50kBase => Tokenizer::R50kBase,
    };

    bpe_for_tokenizer(tokenizer_enum).map_err(|e| anyhow::anyhow!(e))
}

/// Returns the model information based on the provided encoding.
///
/// # Arguments
///
/// * `encoding` - An optional string specifying the encoding to use for retrieving model information.
///   Supported encodings: "o200k_base", "cl100k" (default).
///
/// # Returns
///
/// * `&'static str` - A string describing the models associated with the specified encoding.
pub fn get_model_info(tokenizer_name: TokenizerChoice) -> &'static str {
    match tokenizer_name {
        TokenizerChoice::O200kBase => "GPT-4o models, o1 models",
        TokenizerChoice::Cl100k => "ChatGPT models, text-embedding-ada-002",
        TokenizerChoice::P50kBase => "Code models, text-davinci-002, text-davinci-003",
        TokenizerChoice::P50kEdit => {
            "Edit models like text-davinci-edit-001, code-davinci-edit-001"
        }
        TokenizerChoice::R50kBase => "GPT-3 models like davinci",
    }
}

/// Counts the tokens in the rendered text using the specified encoding.
///
/// # Arguments
///
/// * `text` - The text to count tokens for.
/// * `tokenizer_name` - The tokenizer encoding to use for token counting.
///
/// # Returns
///
/// * `usize` - The number of tokens in the text.
// --- Real count_tokens ---
#[cfg(feature = "token_map")]
pub fn count_tokens(text: &str, tokenizer_name: TokenizerChoice) -> Result<usize> {
    let bpe = get_tokenizer(tokenizer_name)?;
    Ok(bpe.encode_with_special_tokens(text).len())
}

// --- Stub count_tokens for when feature is disabled ---
#[cfg(not(feature = "token_map"))]
pub fn count_tokens(text: &str, _tokenizer_name: TokenizerChoice) -> Result<usize> {
    if text.is_empty() {
        return Ok(0);
    }
    const AVG_CHARS_PER_TOKEN: usize = 4;
    // Return a heuristic count, ensuring it's at least 1 if text is not empty.
    Ok(text.chars().count().div_ceil(AVG_CHARS_PER_TOKEN))
}
