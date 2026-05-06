#![cfg(feature = "token_map")]

use std::io::IsTerminal;
use std::sync::OnceLock;
use terminal_size;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use code2prompt_core::common::format::{self, TokenFormatStyle};
use crate::ui::colors::{ColorRenderer, NoOpColorRenderer, create_color_renderer};
pub use code2prompt_core::engine::analysis::{
    EntryMetadata, TokenMapEntry, generate_token_map_with_limit,
};


/// Constants for token map layout calculations
const MIN_BAR_WIDTH: usize = 10;
const BAR_BG: char = ' '; // Use a simple space for the background for a cleaner look

#[derive(Debug, Clone)]
struct TerminalInfo {
    width: usize,
    supports_color: bool,
}

static TERMINAL_INFO: OnceLock<TerminalInfo> = OnceLock::new();

impl TerminalInfo {
    fn get() -> &'static Self {
        TERMINAL_INFO.get_or_init(|| {
            let is_tty = std::io::stdout().is_terminal();
            let width = if is_tty {
                terminal_size::terminal_size()
                    .map(|(terminal_size::Width(w), _)| w as usize)
                    .unwrap_or(120)
            } else {
                120
            };
            Self {
                width,
                supports_color: is_tty && std::env::var_os("NO_COLOR").is_none(),
            }
        })
    }
}

#[derive(Debug, Clone)]
struct CachedEntry {
    sanitized_name: String,
    name_width: usize,
}

#[derive(Debug)]
struct BarRenderer {
    buffer: String,
}

impl BarRenderer {
    fn new(max_width: usize) -> Self {
        Self {
            buffer: String::with_capacity(max_width),
        }
    }

    fn render_into(&mut self, parent_bar: &str, percentage: f64, bar_width: usize) -> &str {
        self.buffer.clear();
        if bar_width == 0 {
            return &self.buffer;
        }

        let filled_width = (percentage / 100.0 * bar_width as f64).round() as usize;

        // 1. Draw the solid part for this entry.
        self.buffer.extend(std::iter::repeat_n('█', filled_width));

        // 2. Fill the remainder with the parent's bar texture.
        if filled_width < bar_width {
            let remaining_width = bar_width - filled_width;
            self.buffer
                .extend(parent_bar.chars().skip(filled_width).take(remaining_width));
        }

        &self.buffer
    }
}

fn sanitize_for_terminal(input: &str) -> String {
    input.chars().filter(|c| !c.is_control()).collect()
}

#[derive(Debug, Clone)]
struct LayoutMetrics {
    max_tok_w: usize,
    name_column_width: usize,
    bar_width: usize,
    cached_entries: Vec<CachedEntry>,
}

impl LayoutMetrics {
    fn calculate(entries: &[TokenMapEntry], total_tokens: usize) -> Self {
        // Safety margin to prevent wrapping on some terminals
        let term_width = TerminalInfo::get().width.saturating_sub(1);

        let max_tok_w = entries
            .iter()
            .map(|e| {
                format::display_tokens(e.tokens, TokenFormatStyle::Map)
                    .to_string()
                    .len()
            })
            .chain(std::iter::once(
                format::display_tokens(total_tokens, TokenFormatStyle::Map)
                    .to_string()
                    .len(),
            ))
            .max()
            .unwrap_or(4);

        let cached_entries = entries
            .iter()
            .map(|entry| {
                let sanitized_name = sanitize_for_terminal(&entry.name);
                let name_width = sanitized_name.width();
                CachedEntry {
                    sanitized_name,
                    name_width,
                }
            })
            .collect();

        // New Layout: [Name] │[Bar]│ [Tokens] [Perc]
        // Separators:
        // 1. " │" (2 chars) between Name and Bar
        // 2. "│ " (2 chars) between Bar and Tokens
        // 3. " "  (1 char) between Tokens and %
        // 4. Perc is 5 chars
        // Total Fixed Overhead = 2 + 2 + 1 + 5 + max_tok_w = 10 + max_tok_w
        let fixed_overhead = 10 + max_tok_w;

        let available_width = term_width.saturating_sub(fixed_overhead);

        // Allocate ~40% of available space to the name column, capping it for readability.
        let desired_name_width = (available_width as f32 * 0.40).round() as usize;
        let name_column_width = desired_name_width.clamp(10, 60);

        // The bar gets the rest of the space.
        let bar_width = available_width
            .saturating_sub(name_column_width)
            .max(MIN_BAR_WIDTH);

        Self {
            max_tok_w,
            name_column_width,
            bar_width,
            cached_entries,
        }
    }
}

struct RowRenderer<'a> {
    metrics: &'a LayoutMetrics,
    color_renderer: Box<dyn ColorRenderer>,
}

impl<'a> RowRenderer<'a> {
    fn new(metrics: &'a LayoutMetrics) -> Self {
        let color_renderer = if TerminalInfo::get().supports_color {
            create_color_renderer()
        } else {
            Box::new(NoOpColorRenderer)
        };
        Self {
            metrics,
            color_renderer,
        }
    }

    /// Renders tree prefix with consistent 4-char width per level.
    fn render_prefix(&self, entry: &TokenMapEntry, active_depths: &mut [bool]) -> String {
        let mut prefix = String::with_capacity(entry.depth * 4);
        for &active in active_depths.iter().take(entry.depth) {
            prefix.push_str(if active { "│   " } else { "    " });
        }

        if entry.depth > 0 {
            prefix.push_str(if entry.is_last {
                "└── "
            } else {
                "├── "
            });
        }

        if entry.depth < active_depths.len() {
            active_depths[entry.depth] = !entry.is_last;
        }
        prefix
    }

    /// Renders the name and pads it to fill the entire name column.
    fn render_name_padded(&self, entry: &TokenMapEntry, prefix: &str, idx: usize) -> String {
        let prefix_w = UnicodeWidthStr::width(prefix);
        let name_w = self.metrics.cached_entries[idx].name_width;
        let total_name_col_w = self.metrics.name_column_width;
        let avail_for_name = total_name_col_w.saturating_sub(prefix_w);
        let sanitized_name = &self.metrics.cached_entries[idx].sanitized_name;

        let (truncated_name, final_width) = if name_w > avail_for_name {
            if avail_for_name <= 1 {
                ("…".to_string(), 1)
            } else {
                let mut current_width = 0;
                let truncated: String = sanitized_name
                    .chars()
                    .take_while(|c| {
                        let char_width = c.width().unwrap_or(1);
                        if current_width + char_width > avail_for_name - 1 {
                            return false;
                        }
                        current_width += char_width;
                        true
                    })
                    .collect();
                let final_s = format!("{}…", truncated);
                let final_w = final_s.as_str().width();
                (final_s, final_w)
            }
        } else {
            (sanitized_name.clone(), name_w)
        };

        let colorized_name = self.color_renderer.colorize_name(entry, truncated_name);
        let padding = total_name_col_w.saturating_sub(prefix_w + final_width);

        format!("{}{}{}", prefix, colorized_name, " ".repeat(padding))
    }

    fn render_bar<'b>(
        &self,
        entry: &TokenMapEntry,
        parent_bars: &'b mut [String],
        bar_renderer: &mut BarRenderer,
    ) -> &'b str {
        let parent_bar = if entry.depth == 0 {
            BAR_BG.to_string().repeat(self.metrics.bar_width)
        } else {
            // unwrap is safe because parent_bars is sized for max_depth
            parent_bars.get(entry.depth - 1).unwrap().clone()
        };

        let new_bar_slice =
            bar_renderer.render_into(&parent_bar, entry.percentage, self.metrics.bar_width);

        if let Some(bar_slot) = parent_bars.get_mut(entry.depth) {
            bar_slot.clear();
            bar_slot.push_str(new_bar_slice);
        }

        parent_bars.get(entry.depth).map_or("", |s| s.as_str())
    }
}

pub fn print_token_map(entries: &[TokenMapEntry], total_tokens: usize) -> anyhow::Result<()> {
    if entries.is_empty() {
        return Ok(());
    }

    println!(
        "[i] File Token Map (Sum of file tokens: {})",
        thousands::Separable::separate_with_commas(&total_tokens)
    );

    let metrics = LayoutMetrics::calculate(entries, total_tokens);
    let row_renderer = RowRenderer::new(&metrics);
    let mut parent_bars: Vec<String> =
        vec![String::new(); entries.iter().map(|e| e.depth).max().unwrap_or(0) + 1];
    let mut active_depths = vec![false; entries.iter().map(|e| e.depth).max().unwrap_or(0) + 2];
    let mut bar_renderer = BarRenderer::new(metrics.bar_width);

    for (idx, entry) in entries.iter().enumerate() {
        let prefix = row_renderer.render_prefix(entry, &mut active_depths);
        let name_part = row_renderer.render_name_padded(entry, &prefix, idx);
        let bar = row_renderer.render_bar(entry, &mut parent_bars, &mut bar_renderer);

        let tokens_str = format::display_tokens(entry.tokens, TokenFormatStyle::Map);
        let perc_str = format!("{:>4.0}%", entry.percentage);

        println!(
            "{} │{}│ {:>tok_w$} {}",
            name_part,
            bar,
            tokens_str,
            perc_str,
            tok_w = metrics.max_tok_w
        );
    }

    Ok(())
}
