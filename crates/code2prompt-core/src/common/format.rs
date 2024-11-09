//! A centralized module for user-facing formatting utilities.

use std::fmt::{self, Display};
use std::path::Path;

use anyhow::Result;
use thousands::Separable;

/// Defines the style for formatting token counts.
pub enum TokenFormatStyle {
    /// A compact format suitable for narrow TUI columns (e.g., "3.2k", "11k").
    Compact,
    /// A format suitable for the visual token map (e.g., "123K", "2M").
    Map,
}

pub struct TokenDisplay {
    value: usize,
    style: TokenFormatStyle,
}

impl Display for TokenDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.style {
            TokenFormatStyle::Compact => match self.value {
                0..=999 => write!(f, "{}", self.value.separate_with_commas()),
                1_000..=9_999 => write!(f, "{:.1}k", self.value as f64 / 1_000.0),
                _ => write!(f, "{:.0}k", self.value as f64 / 1_000.0),
            },
            TokenFormatStyle::Map => {
                if self.value >= 1_000_000 {
                    let millions = (self.value + 500_000) / 1_000_000;
                    write!(f, "{}M", millions)
                } else if self.value >= 1_000 {
                    let thousands = (self.value + 500) / 1_000;
                    write!(f, "{}K", thousands)
                } else {
                    write!(f, "{}", self.value)
                }
            }
        }
    }
}

pub fn display_tokens(value: usize, style: TokenFormatStyle) -> TokenDisplay {
    TokenDisplay { value, style }
}

/// Creates a user-friendly label for a path.
/// Used in UI headers and tree roots. Takes the file_name, or if that's
/// missing, the last component of the fallback root.
pub fn format_path_label(p: &Path, fallback_root: &Path) -> Result<String> {
    if p.file_name().is_none() {
        Ok(fallback_root
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| ".".to_owned()))
    } else {
        Ok(p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned())
    }
}
