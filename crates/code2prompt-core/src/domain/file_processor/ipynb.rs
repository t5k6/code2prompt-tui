//! Jupyter notebook processor: cells, not raw JSON.
//!
//! Converts an `.ipynb` document into markdown cells (when configured) and
//! fenced code cells, optionally followed by their outputs. Any parse
//! problem falls back to the default text decoding of the raw file, so a
//! malformed notebook is still included verbatim instead of vanishing.

use std::path::Path;

use serde_json::Value;

use super::{DefaultTextProcessor, FileProcessor, IpynbProcessorConfig};

pub struct JupyterNotebookProcessor {
    config: IpynbProcessorConfig,
}

impl JupyterNotebookProcessor {
    pub fn new(config: IpynbProcessorConfig) -> Self {
        Self { config }
    }
}

impl FileProcessor for JupyterNotebookProcessor {
    fn process(&self, content: &[u8], path: &Path) -> String {
        let text = DefaultTextProcessor.process(content, path);
        match self.render_cells(&text) {
            Some(rendered) if !rendered.trim().is_empty() => rendered,
            _ => text,
        }
    }
}

impl JupyterNotebookProcessor {
    fn render_cells(&self, text: &str) -> Option<String> {
        let doc: Value = serde_json::from_str(text).ok()?;
        let cells = doc.get("cells")?.as_array()?;

        let mut out = String::new();
        let mut code_cells = 0usize;

        for cell in cells {
            let cell_type = cell.get("cell_type")?.as_str().unwrap_or("");
            let source = cell_source(cell);
            match cell_type {
                "markdown" => {
                    if self.config.include_markdown && !source.trim().is_empty() {
                        out.push_str(source.trim_end());
                        out.push_str("\n\n");
                    }
                }
                "code" => {
                    if self.config.max_code_cells > 0
                        && code_cells >= self.config.max_code_cells
                    {
                        continue;
                    }
                    code_cells += 1;
                    let language = cell_language(cell);
                    out.push_str(&format!("```{language}\n{}\n```\n\n", source.trim_end()));
                    if self.config.include_outputs {
                        let outputs = cell_outputs(cell);
                        if !outputs.trim().is_empty() {
                            out.push_str(&format!("```text\n{}\n```\n\n", outputs.trim_end()));
                        }
                    }
                }
                _ => {}
            }
        }

        Some(out.trim_end().to_string())
    }
}

/// Notebook `source`/`text` fields are either a single string or a list of
/// line strings (nbformat convention); both normalise to one string.
fn joined_lines(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.as_str())
            .collect::<Vec<_>>()
            .concat(),
        _ => String::new(),
    }
}

fn cell_source(cell: &Value) -> String {
    joined_lines(cell.get("source"))
}

fn cell_language(cell: &Value) -> String {
    let from_metadata = cell
        .get("metadata")
        .and_then(|m| m.get("language_info"))
        .and_then(|l| l.get("name"))
        .and_then(|n| n.as_str());
    let from_kernelspec = cell
        .get("metadata")
        .and_then(|m| m.get("kernelspec"))
        .and_then(|k| k.get("language"))
        .and_then(|n| n.as_str());
    from_metadata
        .or(from_kernelspec)
        .unwrap_or("python")
        .to_string()
}

fn cell_outputs(cell: &Value) -> String {
    let mut out = String::new();
    let Some(outputs) = cell.get("outputs").and_then(|o| o.as_array()) else {
        return out;
    };
    for output in outputs {
        let text = match output.get("output_type").and_then(|t| t.as_str()) {
            Some("stream") => joined_lines(output.get("text")),
            Some("execute_result") | Some("display_data") => output
                .get("data")
                .and_then(|d| d.get("text/plain"))
                .map(|v| joined_lines(Some(v)))
                .unwrap_or_default(),
            Some("error") => {
                let ename = output.get("ename").and_then(|v| v.as_str()).unwrap_or("");
                let evalue = output.get("evalue").and_then(|v| v.as_str()).unwrap_or("");
                if ename.is_empty() {
                    evalue.to_string()
                } else if evalue.is_empty() {
                    ename.to_string()
                } else {
                    format!("{ename}: {evalue}")
                }
            }
            _ => String::new(),
        };
        if !text.trim().is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(text.trim_end());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::file_processor::IpynbProcessorConfig;

    fn processor() -> JupyterNotebookProcessor {
        JupyterNotebookProcessor::new(IpynbProcessorConfig {
            enabled: true,
            ..Default::default()
        })
    }

    const NB: &str = r##"{
        "cells": [
            {"cell_type": "markdown", "source": ["# Title\n", "body"]},
            {"cell_type": "code", "execution_count": 1,
             "metadata": {"language_info": {"name": "rust"}},
             "source": ["fn main() {}\n"],
             "outputs": [{"output_type": "stream", "name": "stdout", "text": ["ran\n"]}]},
            {"cell_type": "raw", "source": ["raw!"]}
        ]
    }"##;

    #[test]
    fn renders_markdown_and_code_cells_skips_raw() {
        let out = processor().process(NB.as_bytes(), Path::new("x.ipynb"));
        assert!(out.contains("# Title\nbody"), "markdown missing:\n{out}");
        assert!(out.contains("```rust\nfn main() {}\n```"), "code missing:\n{out}");
        assert!(!out.contains("raw!"), "raw cell leaked:\n{out}");
    }

    #[test]
    fn outputs_only_when_enabled() {
        let without = processor().process(NB.as_bytes(), Path::new("x.ipynb"));
        assert!(!without.contains("ran"), "outputs leaked by default:\n{without}");

        let p = JupyterNotebookProcessor::new(IpynbProcessorConfig {
            enabled: true,
            include_outputs: true,
            ..Default::default()
        });
        let with = p.process(NB.as_bytes(), Path::new("x.ipynb"));
        assert!(with.contains("ran"), "outputs missing when enabled:\n{with}");
    }

    #[test]
    fn max_code_cells_caps_code_but_keeps_markdown() {
        let nb = r#"{"cells":[
            {"cell_type":"markdown","source":["intro"]},
            {"cell_type":"code","source":["a = 1"]},
            {"cell_type":"code","source":["b = 2"]}
        ]}"#;
        let p = JupyterNotebookProcessor::new(IpynbProcessorConfig {
            enabled: true,
            max_code_cells: 1,
            ..Default::default()
        });
        let out = p.process(nb.as_bytes(), Path::new("x.ipynb"));
        assert!(out.contains("intro") && out.contains("a = 1"), "{out}");
        assert!(!out.contains("b = 2"), "cap ignored:\n{out}");
    }

    #[test]
    fn malformed_notebook_falls_back_to_raw_text() {
        let out = processor().process(b"not json at all", Path::new("x.ipynb"));
        assert_eq!(out, "not json at all");
    }

    #[test]
    fn string_source_form_is_supported() {
        let nb = r#"{"cells":[{"cell_type":"code","source":"y = 2"}]}"#;
        let out = processor().process(nb.as_bytes(), Path::new("x.ipynb"));
        assert!(out.contains("y = 2"), "{out}");
    }
}
