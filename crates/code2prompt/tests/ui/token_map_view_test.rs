use super::super::token_map_view::{BarRenderer, LayoutMetrics, RowRenderer, TokenMapEntry};
use crate::engine::model::{FileMetadata, TokenMapEntryMetadata};
#[cfg(feature = "colors")]
use lscolors::{LsColors, Style};
use unicode_width::UnicodeWidthStr;

#[test]
fn test_layout_metrics_calculate() {
    let entries = vec![
        TokenMapEntry {
            name: "file1.rs".to_string(),
            path: "src/file1.rs".to_string(),
            tokens: 100,
            percentage: 50.0,
            depth: 0,
            is_last: false,
            metadata: TokenMapEntryMetadata {
                is_dir: false,
                file_metadata: FileMetadata::default(),
            },
        },
        TokenMapEntry {
            name: "file2.rs".to_string(),
            path: "src/file2.rs".to_string(),
            tokens: 200,
            percentage: 25.0,
            depth: 1,
            is_last: true,
            metadata: TokenMapEntryMetadata {
                is_dir: false,
                file_metadata: FileMetadata::default(),
            },
        },
    ];
    let total_tokens = 400;

    let metrics = LayoutMetrics::calculate(&entries, total_tokens);

    assert!(metrics.term_width > 0);
    assert_eq!(metrics.max_tok_w, 3); // 100, 200, 400 format to 3 chars
    assert_eq!(metrics.max_depth, 1);
    assert!(metrics.max_name_len > 0);
    assert!(metrics.bar_width >= 10);
}

#[test]
fn test_render_prefix_root_first() {
    let entries = vec![
        TokenMapEntry {
            name: "root".to_string(),
            path: "/root".to_string(),
            tokens: 100,
            percentage: 100.0,
            depth: 0,
            is_last: false,
            metadata: TokenMapEntryMetadata::default(),
        },
        // more entries to test has_child
    ];

    let metrics = LayoutMetrics::calculate(&entries, 100);
    let renderer = RowRenderer::new(&metrics);
    let mut active_depths = vec![false; metrics.max_depth + 1];

    let prefix = renderer.render_prefix(&entries[0], 0, &entries, &mut active_depths);
    assert!(prefix.is_empty());
}

#[test]
fn test_render_prefix_leaf_last() {
    let entries = vec![
        TokenMapEntry {
            name: "parent".to_string(),
            path: "/parent".to_string(),
            tokens: 100,
            percentage: 100.0,
            depth: 0,
            is_last: false,
            metadata: TokenMapEntryMetadata::default(),
        },
        TokenMapEntry {
            name: "child".to_string(),
            path: "/parent/child".to_string(),
            tokens: 50,
            percentage: 50.0,
            depth: 1,
            is_last: true,
            metadata: TokenMapEntryMetadata::default(),
        },
    ];

    let metrics = LayoutMetrics::calculate(&entries, 100);
    let renderer = RowRenderer::new(&metrics);
    let mut active_depths = vec![false; metrics.max_depth + 1];

    let prefix = renderer.render_prefix(&entries[1], 1, &entries, &mut active_depths);
    assert!(prefix.contains("└─"));
}

#[test]
fn test_render_name_no_truncation() {
    let entry = TokenMapEntry {
        name: "short_name.rs".to_string(),
        path: "src/short_name.rs".to_string(),
        tokens: 100,
        percentage: 50.0,
        depth: 0,
        is_last: false,
        metadata: TokenMapEntryMetadata::default(),
    };

    let metrics = LayoutMetrics::calculate(&vec![entry.clone()], 100);
    let renderer = RowRenderer::new(&metrics);

    let prefix = "  ".to_string();
    let name = renderer.render_name(&entry, &prefix, 0);
    assert_eq!(name, "short_name.rs");
}

#[test]
fn test_render_name_truncation() {
    let entry = TokenMapEntry {
        name: "very_long_filename_that_exceeds_the_available_space.rs".to_string(),
        path: "src/very_long_filename_that_exceeds_the_available_space.rs".to_string(),
        tokens: 100,
        percentage: 50.0,
        depth: 0,
        is_last: false,
        metadata: TokenMapEntryMetadata::default(),
    };

    let metrics = LayoutMetrics::calculate(&vec![entry.clone()], 100);
    let renderer = RowRenderer::new(&metrics);

    let prefix = "│ ".to_string(); // width 2
    let name = renderer.render_name(&entry, &prefix, 0);
    assert!(name.ends_with("…"));
}

#[test]
fn test_render_bar_root() {
    let entry = TokenMapEntry {
        name: "root".to_string(),
        path: "/root".to_string(),
        tokens: 100,
        percentage: 100.0,
        depth: 0,
        is_last: false,
        metadata: TokenMapEntryMetadata::default(),
    };

    let metrics = LayoutMetrics::calculate(&vec![entry.clone()], 100);
    let renderer = RowRenderer::new(&metrics);
    let mut bar_renderer = BarRenderer::new(metrics.bar_width);

    let mut parent_bars = vec![String::new(); metrics.max_depth + 1];
    if metrics.bar_width > 0 {
        parent_bars[0] = "█".repeat(metrics.bar_width);
    }

    let bar = renderer.render_bar(&entry, &mut parent_bars, &mut bar_renderer);
    assert_eq!(bar.len(), 30);
    assert!(bar.chars().all(|c| c == '█')); // 100% filled
}

#[test]
fn test_render_bar_child_partial() {
    let parent_entry = TokenMapEntry {
        name: "parent".to_string(),
        path: "/parent".to_string(),
        tokens: 200,
        percentage: 100.0,
        depth: 0,
        is_last: false,
        metadata: TokenMapEntryMetadata::default(),
    };

    let child_entry = TokenMapEntry {
        name: "child".to_string(),
        path: "/parent/child".to_string(),
        tokens: 100,
        percentage: 50.0,
        depth: 1,
        is_last: true,
        metadata: TokenMapEntryMetadata::default(),
    };

    let metrics = LayoutMetrics::calculate(&vec![parent_entry.clone(), child_entry.clone()], 300);
    let renderer = RowRenderer::new(&metrics);
    let mut bar_renderer = BarRenderer::new(metrics.bar_width);

    let mut parent_bars = vec![String::new(); metrics.max_depth + 1];
    if metrics.bar_width > 0 {
        parent_bars[0] = "█".repeat(metrics.bar_width);
    }

    // First render parent to initialize
    let _ = renderer.render_bar(&parent_entry, &mut parent_bars, &mut bar_renderer);

    // Now render child
    let bar = renderer.render_bar(&child_entry, &mut parent_bars, &mut bar_renderer);
    assert_eq!(bar.len(), 30);
    // Should have ~15 full blocks, then shaded
    let full_blocks = bar.chars().take_while(|&c| *c == '█').count();
    assert!(full_blocks >= 14 && full_blocks <= 16); // 50% of 30
}

#[cfg(feature = "colors")]
#[test]
fn test_render_name_coloring() {
    let entry = TokenMapEntry {
        name: "test.rs".to_string(),
        path: "src/test.rs".to_string(),
        tokens: 100,
        percentage: 50.0,
        depth: 0,
        is_last: false,
        metadata: TokenMapEntryMetadata {
            is_dir: false,
            file_metadata: FileMetadata::default(),
        },
    };

    let metrics = LayoutMetrics::calculate(&vec![entry.clone()], 100);
    let renderer = RowRenderer::new(&metrics);

    let prefix = "  ".to_string();
    let name = renderer.render_name(&entry, &prefix, 0);

    // Should contain ANSI color codes
    assert!(name.contains('\x1b')); // ESC character for ANSI
    assert!(name.starts_with('\x1b')); // Should start with color code
}

#[test]
fn test_display_token_map_empty() {
    let entries: Vec<TokenMapEntry> = vec![];
    let total_tokens = 0;

    // Capture stdout or just verify logic
    // Since this is a println!, we can test the early return
    let metrics = LayoutMetrics::calculate(&entries, total_tokens);
    assert_eq!(metrics.max_depth, 0);
    // The function should return early without rendering
}
