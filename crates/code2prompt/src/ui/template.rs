//! This module contains UI-related functions for templates,
//! such as prompting for variables, file I/O, and template source resolution.
//!
//! Core template engine logic has been moved to `code2prompt_core::engine::template`.

use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use sha2::{Digest, Sha256};

// Re-export core template engine functionality from the engine module
pub use code2prompt_core::domain::config::OutputFormat;
pub use code2prompt_core::engine::template::extract_placeholders;
#[cfg(feature = "templating")]
pub use code2prompt_core::engine::template::{handlebars_setup, render_template};

use crate::APP_NAME;

/// A trait for sources that can provide template content.
pub trait TemplateSource {
    /// Loads the template content and its hash.
    fn load(&self) -> Result<(Cow<'static, str>, String)>;
}

pub struct FileTemplateSource {
    pub candidates: Vec<PathBuf>,
}

impl TemplateSource for FileTemplateSource {
    fn load(&self) -> Result<(Cow<'static, str>, String)> {
        for path in &self.candidates {
            if path.exists() {
                let content = std::fs::read_to_string(path)
                    .with_context(|| format!("Failed to read template file: {}", path.display()))?;
                let hash = hash_content(&content);
                return Ok((content.into(), hash));
            }
        }
        anyhow::bail!("No template file found in candidate paths.")
    }
}

pub struct BuiltinTemplateSource;

impl TemplateSource for BuiltinTemplateSource {
    fn load(&self) -> Result<(Cow<'static, str>, String)> {
        Ok((
            code2prompt_core::engine::builtin_templates::default_template().into(),
            "builtin".into(),
        ))
    }
}

/// Hashes a string using SHA256 and returns a hex string.
pub fn hash_content(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn resolve_template(
    project_path: &Path,
    tpl_arg: &Option<PathBuf>,
) -> Result<(Cow<'static, str>, String)> {
    let mut candidates = Vec::new();
    if let Some(path) = tpl_arg {
        candidates.push(path.clone());
    }
    candidates.push(project_path.join(format!(".{}/template.hbs", APP_NAME)));
    if let Some(config_dir) = dirs::config_dir() {
        candidates.push(config_dir.join(format!("{}/template.hbs", APP_NAME)));
    }

    let file_source = FileTemplateSource { candidates };
    match file_source.load() {
        Ok(result) => Ok(result),
        Err(e) => {
            // An explicit `--template <path>` that does not exist on disk may
            // still name an embedded builtin (bare stem or `.hbs` file name);
            // only a truly unknown name is an error.
            if let Some(path) = tpl_arg {
                if let Some(content) =
                    code2prompt_core::engine::builtin_templates::builtin_template(&path.to_string_lossy())
                {
                    return Ok((content.into(), "builtin".into()));
                }
                return Err(e);
            }
            BuiltinTemplateSource.load()
        }
    }
}

// All template engine logic has been moved to code2prompt_core::engine::template
// and is re-exported above for backward compatibility

/// Writes the rendered template to a specified output file.
pub fn write_to_file(output_path: &str, rendered: &str) -> Result<()> {
    let file = std::fs::File::create(output_path)?;
    let mut writer = std::io::BufWriter::new(file);
    writer
        .write_all(rendered.as_bytes())
        .with_context(|| format!("Failed to write rendered output to {}", output_path))?;

    #[cfg(feature = "colors")]
    {
        use anstyle::{AnsiColor, Style};
        const BOLD: Style = Style::new().bold();
        const WHITE_BOLD: Style = BOLD.fg_color(Some(anstyle::Color::Ansi(AnsiColor::White)));
        const GREEN_BOLD: Style = BOLD.fg_color(Some(anstyle::Color::Ansi(AnsiColor::Green)));
        const GREEN: Style = Style::new().fg_color(Some(anstyle::Color::Ansi(AnsiColor::Green)));

        println!(
            "{}[{}✓{}] {}Prompt written to file: {}{}",
            WHITE_BOLD.render(),
            GREEN_BOLD.render(),
            WHITE_BOLD.render(),
            GREEN.render(),
            output_path,
            GREEN.render_reset()
        );
    }
    #[cfg(not(feature = "colors"))]
    {
        println!("[✓] Prompt written to file: {}", output_path);
    }

    Ok(())
}

#[cfg(feature = "interactive")]
pub fn prompt_for_variables(
    vars_to_prompt: &[String],
    cached_vars: &code2prompt_core::common::HashMap<String, String>,
) -> Result<code2prompt_core::common::HashMap<String, String>> {
    use inquire::Text;

    let mut new_vars = code2prompt_core::common::HashMap::default();
    for var in vars_to_prompt {
        let prompt_text = format!("Enter value for '{var}': ");
        let mut prompt = Text::new(&prompt_text);

        if let Some(cached_val) = cached_vars.get(var) {
            prompt = prompt.with_default(cached_val);
        }

        let answer = prompt
            .with_help_message("This value will be cached for the next run.")
            .prompt()?;

        new_vars.insert(var.clone(), answer);
    }
    Ok(new_vars)
}
