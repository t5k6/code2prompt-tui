//! Per-format file processors.
//!
//! A [`FileProcessor`] turns raw file bytes into the text representation
//! that ends up in the prompt. The default processor decodes text by
//! detected encoding (see `default`); specialised processors may restructure
//! a format (e.g. Jupyter notebooks to their cells) — but only when the
//! user explicitly opts in via [`FileProcessorsConfig`], never by default.
//!
//! Deliberately *not* implemented: CSV/TSV/JSONL schema-sample reduction.
//! Silently replacing file contents with a schema summary would violate
//! this tool's correctness-first, explicit-selection contract; if such a
//! processor is ever added it must be opt-in like the notebook one.

pub mod default;
pub mod ipynb;

pub use default::DefaultTextProcessor;
pub use ipynb::JupyterNotebookProcessor;

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Configuration for the Jupyter notebook (`.ipynb`) processor.
///
/// Fork policy differs from upstream's defaults on purpose: enabling the
/// processor is itself the opt-in, so when enabled it keeps *all* code
/// cells (`max_code_cells: 0` = unlimited) and markdown cells instead of
/// silently truncating/dropping them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct IpynbProcessorConfig {
    /// Master switch. The notebook processor only runs when true.
    pub enabled: bool,
    /// Maximum number of code cells to emit; `0` means unlimited.
    pub max_code_cells: usize,
    /// Include cell outputs (stdout / text/plain / errors) after each code cell.
    pub include_outputs: bool,
    /// Include markdown cells in the processed output.
    pub include_markdown: bool,
}

impl Default for IpynbProcessorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_code_cells: 0,
            include_outputs: false,
            include_markdown: true,
        }
    }
}

/// Configuration for all file processors.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FileProcessorsConfig {
    pub ipynb: IpynbProcessorConfig,
}

/// Strategy for converting raw file bytes into prompt text.
///
/// Implementations must be total: on any parse problem they fall back to
/// the default text decoding rather than failing the traversal.
pub trait FileProcessor: Send + Sync {
    fn process(&self, content: &[u8], path: &Path) -> String;
}

/// Factory: returns the processor for `extension` (without dot, any case).
///
/// Only `.ipynb` has a specialised processor, and only when explicitly
/// enabled in `config`; everything else uses [`DefaultTextProcessor`].
pub fn get_processor_for_extension(
    extension: Option<&str>,
    config: &FileProcessorsConfig,
) -> Box<dyn FileProcessor> {
    match extension {
        Some(ext) if ext.eq_ignore_ascii_case("ipynb") && config.ipynb.enabled => {
            Box::new(JupyterNotebookProcessor::new(config.ipynb.clone()))
        }
        _ => Box::new(DefaultTextProcessor),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn default_config_disables_ipynb_processor() {
        let cfg = FileProcessorsConfig::default();
        let p = get_processor_for_extension(Some("ipynb"), &cfg);
        // Disabled: falls back to text decoding (raw JSONL-ish text kept).
        assert_eq!(p.process(br#"{"cells":[]}"#, Path::new("x.ipynb")), r#"{"cells":[]}"#);
    }

    #[test]
    fn unknown_extensions_use_default_processor() {
        let cfg = FileProcessorsConfig::default();
        for ext in [None, Some("rs"), Some("csv"), Some("md")] {
            let p = get_processor_for_extension(ext, &cfg);
            assert_eq!(p.process("héllo".as_bytes(), Path::new("x")), "héllo");
        }
    }

    #[test]
    fn ipynb_enabled_case_insensitive() {
        let cfg = FileProcessorsConfig {
            ipynb: IpynbProcessorConfig {
                enabled: true,
                ..Default::default()
            },
        };
        let nb = br#"{"cells":[{"cell_type":"code","source":["x = 1"]}]}"#;
        let p = get_processor_for_extension(Some("IPYNB"), &cfg);
        assert!(p.process(nb, Path::new("x.ipynb")).contains("x = 1"));
    }
}
