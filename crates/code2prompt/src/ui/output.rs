use anyhow::Result;
use serde_json::json;

use code2prompt_core::domain::{
    config::{Code2PromptConfig, OutputFormat, TokenFormat},
    token::get_model_info,
};
use code2prompt_core::engine::visible_arena::VisibleArena;

use crate::ui::cli::Cli;
use crate::ui::template::write_to_file;

#[cfg(feature = "clipboard")]
use crate::ui::clipboard;

#[cfg(feature = "colors")]
use anstyle::{AnsiColor, Style};

/// Handles all final output generation based on CLI arguments.
pub struct OutputHandler<'a> {
    pub rendered: &'a str,
    pub token_count: usize,
    pub view: VisibleArena<'a>,
    pub args: &'a Cli,
    pub config: &'a Code2PromptConfig,
}

impl<'a> OutputHandler<'a> {
    pub fn new(
        rendered: &'a str,
        token_count: usize,
        view: VisibleArena<'a>,
        args: &'a Cli,
        config: &'a Code2PromptConfig,
    ) -> Self {
        Self {
            rendered,
            token_count,
            view,
            args,
            config,
        }
    }

    pub fn handle(&self) -> Result<()> {
        #[cfg(feature = "token_map")]
        if self.args.display.token_map {
            self.handle_token_map()?;
        }
        #[cfg(not(feature = "token_map"))]
        if self.args.display.token_map {
            anyhow::bail!(
                "--token-map requires the 'token_map' feature, which was not included at compile time."
            );
        }

        if self.args.output.output_format == OutputFormat::Json {
            return self.handle_json_output(self.token_count);
        }

        if self.args.output.output_format == OutputFormat::Xml {
            return self.handle_xml_output(self.token_count);
        }

        if self.should_show_tokens() {
            self.display_token_count(self.token_count);
        }

        self.handle_final_output()
    }

    fn should_show_tokens(&self) -> bool {
        self.args.output.output_format != OutputFormat::Json
            && self.args.display.tokens == TokenFormat::Format
    }

    #[cfg(feature = "token_map")]
    fn handle_token_map(&self) -> Result<()> {
        use crate::ui::token_map_view::{self, generate_token_map_with_limit};
        use terminal_size;

        let sum = self.view.visible_token_count();
        if sum == 0 {
            return Ok(());
        }

        let lines = self
            .args
            .display
            .token_map_lines
            .or_else(|| {
                terminal_size::terminal_size().map(|(_, h)| (h.0 as usize).saturating_sub(10))
            })
            .unwrap_or(20)
            .max(5);

        let map_entries = generate_token_map_with_limit(
            &self.view,
            Some(lines),
            self.args.display.token_map_min_percent,
        );

        token_map_view::print_token_map(&map_entries, sum)?;
        Ok(())
    }

    fn handle_json_output(&self, total_tokens: usize) -> Result<()> {
        let paths = self.view.visible_file_paths();

        let json_out = json!({
            "prompt": self.rendered,
            "directory_name": self.config.path.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            "token_count": total_tokens,
            "model_info": get_model_info(self.config.tokenizer),
            "files": paths,
        });
        self.write_structured_output(&serde_json::to_string_pretty(&json_out)?)
    }

    fn handle_xml_output(&self, total_tokens: usize) -> Result<()> {
        let paths = self.view.visible_file_paths();
        let mut xml = String::with_capacity(self.rendered.len() + 512);

        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<code2prompt>\n");
        xml.push_str("  <directory_name>");
        xml.push_str(&escape_xml(
            self.config
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(""),
        ));
        xml.push_str("</directory_name>\n");
        xml.push_str(&format!("  <token_count>{total_tokens}</token_count>\n"));
        xml.push_str("  <model_info>");
        xml.push_str(&escape_xml(get_model_info(self.config.tokenizer)));
        xml.push_str("</model_info>\n  <files>\n");
        for path in &paths {
            xml.push_str("    <file>");
            xml.push_str(&escape_xml(path));
            xml.push_str("</file>\n");
        }
        xml.push_str("  </files>\n  <prompt><![CDATA[");
        xml.push_str(&escape_cdata(self.rendered));
        xml.push_str("]]></prompt>\n</code2prompt>");

        self.write_structured_output(&xml)
    }

    /// Structured formats (JSON/XML) follow the regular output destination:
    /// `--output-file` when given, otherwise stdout.
    fn write_structured_output(&self, text: &str) -> Result<()> {
        match &self.args.output.output_file {
            Some(path) => crate::ui::template::write_to_file(path, text),
            None => {
                println!("{text}");
                Ok(())
            }
        }
    }

    fn display_token_count(&self, total_tokens: usize) {
        // In --stdout mode stdout is reserved for the prompt itself.
        let message = {
            #[cfg(feature = "token_map")]
            {
                format!(
                    "[i] Total Prompt Token count: {}, Model info: {}",
                    total_tokens,
                    get_model_info(self.config.tokenizer)
                )
            }
            #[cfg(not(feature = "token_map"))]
            {
                "[i] Token count unavailable: 'token_map' feature not enabled.".to_string()
            }
        };

        if self.args.output.stdout {
            eprintln!("{message}");
        } else {
            println!("{message}");
        }
    }

    fn handle_final_output(&self) -> Result<()> {
        // `--stdout` is documented as "print output to stdout instead of launching
        // the TUI (for scripting)". When set, the prompt must always go to stdout and
        // must never be diverted to the clipboard.
        if self.args.output.stdout {
            println!("{}", self.rendered);
            return Ok(());
        }

        #[cfg(feature = "clipboard")]
        let mut clipboard_ok = false;
        #[cfg(not(feature = "clipboard"))]
        let clipboard_ok = false;

        #[cfg(feature = "clipboard")]
        if !self.args.output.no_clipboard {
            match clipboard::copy_to_clipboard(self.rendered) {
                Ok(_) => {
                    clipboard_ok = true;
                    println!("[✓] Copied to clipboard.");
                }
                Err(e) => {
                    #[cfg(feature = "logging")]
                    tracing::warn!("Clipboard copy failed: {}", e);
                    eprintln!("Warning: Could not copy to clipboard: {}", e);
                }
            }
        }

        if let Some(path) = &self.args.output.output_file {
            write_to_file(path, self.rendered)?;
        } else if !clipboard_ok {
            println!(
                "\n--- PROMPT START ---\n{}\n--- PROMPT END ---",
                self.rendered
            );
        }
        Ok(())
    }
}

pub fn print_summary(path: &str, files: usize) {
    let _ = print_summary_to(&mut std::io::stdout(), path, files);
}

/// Writes the summary to an arbitrary writer (stdout for interactive runs,
/// stderr when `--stdout` reserves stdout for the prompt).
pub fn print_summary_to<W: std::io::Write>(
    w: &mut W,
    path: &str,
    files: usize,
) -> std::io::Result<()> {
    let line = "=".repeat(40);
    writeln!(
        w,
        "\n{line}\n\u{1f4c2} Directory Processed: {path}\n\u{1f4c4} Files Processed: {files}\n{line}"
    )
}

fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escapes CDATA content by splitting any embedded `]]>` terminator.
fn escape_cdata(value: &str) -> String {
    value.replace("]]>", "]]]]><![CDATA[>")
}

pub fn colorize_yellow<S: AsRef<str>>(s: S) -> String {
    #[cfg(feature = "colors")]
    {
        const YELLOW: Style = Style::new().fg_color(Some(anstyle::Color::Ansi(AnsiColor::Yellow)));
        format!("{}{}{}", YELLOW.render(), s.as_ref(), YELLOW.render_reset())
    }
    #[cfg(not(feature = "colors"))]
    {
        s.as_ref().to_string()
    }
}
