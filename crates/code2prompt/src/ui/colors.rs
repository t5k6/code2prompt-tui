#[cfg(feature = "token_map")]
use crate::ui::token_map_view::TokenMapEntry;
#[cfg(all(feature = "token_map", feature = "colors"))]
use {
    anstyle::{Ansi256Color, AnsiColor, Color, RgbColor, Style},
    lscolors::{self, Indicator, LsColors},
};

/// Trait for rendering colored text in the token map view.
#[cfg(feature = "token_map")]
pub trait ColorRenderer {
    /// Colorizes the display name based on entry metadata.
    fn colorize_name(&self, entry: &TokenMapEntry, disp_name: String) -> String;
}

/// No-op color renderer for environments without color support.
#[derive(Debug, Default)]
pub struct NoOpColorRenderer;

#[cfg(feature = "token_map")]
impl ColorRenderer for NoOpColorRenderer {
    fn colorize_name(&self, _entry: &TokenMapEntry, disp_name: String) -> String {
        disp_name
    }
}

/// ANSI color renderer using lscolors for file type detection.
#[cfg(all(feature = "token_map", feature = "colors"))]
#[derive(Debug)]
pub struct AnsiColorRenderer {
    ls_colors: LsColors,
}

#[cfg(all(feature = "token_map", feature = "colors"))]
impl Default for AnsiColorRenderer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(feature = "token_map", feature = "colors"))]
impl AnsiColorRenderer {
    pub fn new() -> Self {
        Self {
            ls_colors: LsColors::from_env().unwrap_or_default(),
        }
    }
}

#[cfg(all(feature = "token_map", feature = "colors"))]
impl ColorRenderer for AnsiColorRenderer {
    fn colorize_name(&self, entry: &TokenMapEntry, disp_name: String) -> String {
        if entry.name == "(other files)" {
            return disp_name;
        }

        let ls_style = if entry.metadata.is_dir {
            self.ls_colors.style_for_indicator(Indicator::Directory)
        } else {
            self.ls_colors
                .style_for_path(std::path::Path::new(&entry.path))
        }
        .cloned()
        .unwrap_or_default();

        let mut style = Style::new();
        if let Some(fg) = ls_style.foreground {
            style = style.fg_color(Some(convert_lscolor_to_anstyle(&fg)));
        }
        if ls_style.font_style.bold {
            style = style.bold();
        }
        if ls_style.font_style.italic {
            style = style.italic();
        }
        if ls_style.font_style.underline {
            style = style.underline();
        }

        format!("{}{}{}", style.render(), disp_name, style.render_reset())
    }
}

#[cfg(all(feature = "token_map", feature = "colors"))]
fn convert_lscolor_to_anstyle(c: &lscolors::Color) -> Color {
    match c {
        lscolors::Color::Black => Color::Ansi(AnsiColor::Black),
        lscolors::Color::Red => Color::Ansi(AnsiColor::Red),
        lscolors::Color::Green => Color::Ansi(AnsiColor::Green),
        lscolors::Color::Yellow => Color::Ansi(AnsiColor::Yellow),
        lscolors::Color::Blue => Color::Ansi(AnsiColor::Blue),
        lscolors::Color::Magenta => Color::Ansi(AnsiColor::Magenta),
        lscolors::Color::Cyan => Color::Ansi(AnsiColor::Cyan),
        lscolors::Color::White => Color::Ansi(AnsiColor::White),
        lscolors::Color::BrightBlack => Color::Ansi(AnsiColor::BrightBlack),
        lscolors::Color::BrightRed => Color::Ansi(AnsiColor::BrightRed),
        lscolors::Color::BrightGreen => Color::Ansi(AnsiColor::BrightGreen),
        lscolors::Color::BrightYellow => Color::Ansi(AnsiColor::BrightYellow),
        lscolors::Color::BrightBlue => Color::Ansi(AnsiColor::BrightBlue),
        lscolors::Color::BrightMagenta => Color::Ansi(AnsiColor::BrightMagenta),
        lscolors::Color::BrightCyan => Color::Ansi(AnsiColor::BrightCyan),
        lscolors::Color::BrightWhite => Color::Ansi(AnsiColor::BrightWhite),
        lscolors::Color::Fixed(n) => Color::Ansi256(Ansi256Color(*n)),
        lscolors::Color::RGB(r, g, b) => Color::Rgb(RgbColor(*r, *g, *b)),
    }
}

/// Creates the appropriate color renderer based on feature flags.
#[cfg(feature = "token_map")]
pub fn create_color_renderer() -> Box<dyn ColorRenderer> {
    #[cfg(all(feature = "token_map", feature = "colors"))]
    {
        Box::new(AnsiColorRenderer::new())
    }
    #[cfg(not(all(feature = "token_map", feature = "colors")))]
    {
        Box::new(NoOpColorRenderer)
    }
}
