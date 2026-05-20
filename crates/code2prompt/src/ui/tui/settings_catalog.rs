use code2prompt_core::engine::config_file::GuiSettings;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum DisplayLine {
    Toggle { label: &'static str, enabled: bool },
    Cycle { label: &'static str, value: String },
}

/// A data-driven representation of a TUI setting.
/// This struct holds the label and function pointers for its behavior,
/// eliminating the need for large `match` statements in the controller.
pub(super) struct Setting {
    /// The function that generates the display line for this setting.
    pub display_fn: fn(&GuiSettings) -> DisplayLine,
    /// The function that cycles the setting's value forward.
    pub cycle_next_fn: fn(&mut GuiSettings),
    /// The function that cycles the setting's value backward.
    pub cycle_prev_fn: fn(&mut GuiSettings),
}

/// A static, data-oriented list of all available TUI settings.
/// To add a new setting, simply add a new entry to this array.
pub(super) static SETTINGS: &[Setting] = &[
    Setting {
        display_fn: |s| DisplayLine::Toggle {
            label: "Show line numbers",
            enabled: s.line_numbers,
        },
        cycle_next_fn: |s| s.line_numbers = !s.line_numbers,
        cycle_prev_fn: |s| s.line_numbers = !s.line_numbers,
    },
    Setting {
        display_fn: |s| DisplayLine::Toggle {
            label: "Include hidden files",
            enabled: s.hidden,
        },
        cycle_next_fn: |s| s.hidden = !s.hidden,
        cycle_prev_fn: |s| s.hidden = !s.hidden,
    },
    Setting {
        display_fn: |s| DisplayLine::Toggle {
            label: "Follow symlinks",
            enabled: s.follow_symlinks,
        },
        cycle_next_fn: |s| s.follow_symlinks = !s.follow_symlinks,
        cycle_prev_fn: |s| s.follow_symlinks = !s.follow_symlinks,
    },
    Setting {
        display_fn: |s| DisplayLine::Toggle {
            label: "Disable ``` code blocks",
            enabled: s.no_codeblock,
        },
        cycle_next_fn: |s| s.no_codeblock = !s.no_codeblock,
        cycle_prev_fn: |s| s.no_codeblock = !s.no_codeblock,
    },
    Setting {
        display_fn: |s| DisplayLine::Cycle {
            label: "Tokenizer",
            value: s.tokenizer.to_string(),
        },
        cycle_next_fn: |s| s.tokenizer = s.tokenizer.next(),
        cycle_prev_fn: |s| s.tokenizer = s.tokenizer.previous(),
    },
    Setting {
        display_fn: |s| DisplayLine::Toggle {
            label: "Include source tree",
            enabled: s.include_source_tree,
        },
        cycle_next_fn: |s| s.include_source_tree = !s.include_source_tree,
        cycle_prev_fn: |s| s.include_source_tree = !s.include_source_tree,
    },
    Setting {
        display_fn: |s| DisplayLine::Cycle {
            label: "Sort files by",
            value: s.sort_method.to_string(),
        },
        cycle_next_fn: |s| s.sort_method = s.sort_method.next(),
        cycle_prev_fn: |s| s.sort_method = s.sort_method.previous(),
    },
];
