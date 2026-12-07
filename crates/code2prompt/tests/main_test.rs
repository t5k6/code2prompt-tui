use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use code2prompt_core::{
    core::arena::{Arena, FileData},
    engine::visibility::VisibilityMask,
};
use std::collections::HashSet;

fn create_test_arena() -> Arena {
    let root_path = PathBuf::from("./");
    let mut arena = Arena::new(root_path);

    let files = vec![
        ("src/main.rs", Some("rs".to_string()), Some(10)),
        ("src/ui/tui.rs", Some("rs".to_string()), Some(20)),
        ("docs/guide.md", Some("md".to_string()), Some(30)),
        ("Cargo.toml", Some("toml".to_string()), Some(5)),
    ];

    for (path_str, extension, token_count) in files {
        let file_data = FileData {
            extension,
            size: 1024,
            mtime: None,
            token_count,
            code: Some(Arc::from("...")),
        };
        arena.add_file(Path::new(path_str), file_data);
    }

    arena.aggregate_stats();
    arena
}

#[test]
fn test_visibility_mask_all_visible() {
    let arena = create_test_arena();
    let mask = VisibilityMask::all_visible(arena.len());

    // All nodes should be visible
    for idx in 0..arena.len() {
        assert!(mask.is_visible(idx), "Node {} should be visible", idx);
    }
}

#[test]
fn test_visibility_mask_compute() {
    let arena = create_test_arena();

    // Select all files
    let mut selected = vec![false; arena.len()];
    for (idx, slot) in selected.iter_mut().enumerate() {
        if let Some(node) = arena.get(idx)
            && !node.is_dir()
        {
            *slot = true;
        }
    }

    // Filter to only rs files
    let mut active_exts = HashSet::new();
    active_exts.insert("rs");

    let mask = VisibilityMask::compute(&arena, &selected, &active_exts);

    // Check that rs files are visible
    let rs_files: Vec<_> = arena
        .iter_files()
        .filter(|(_, node)| node.data.as_file().and_then(|f| f.extension.as_deref()) == Some("rs"))
        .collect();

    for (idx, _) in &rs_files {
        assert!(
            mask.is_visible(*idx),
            "RS file at index {} should be visible",
            idx
        );
    }

    // Check that non-rs files are not visible
    let non_rs_files: Vec<_> = arena
        .iter_files()
        .filter(|(_, node)| node.data.as_file().and_then(|f| f.extension.as_deref()) != Some("rs"))
        .collect();

    for (idx, _) in &non_rs_files {
        assert!(
            !mask.is_visible(*idx),
            "Non-RS file at index {} should not be visible",
            idx
        );
    }
}

#[test]
fn test_arena_file_count() {
    let arena = create_test_arena();
    assert_eq!(arena.file_count(), 4, "Should have 4 files");
}

#[test]
fn test_arena_token_aggregation() {
    let arena = create_test_arena();

    // Root should have total of all tokens (10 + 20 + 30 + 5 = 65)
    let root = arena.get(0).unwrap();
    assert_eq!(root.token_count(), 65, "Root should have 65 tokens total");
}

#[test]
fn test_arena_path_to_string() {
    let arena = create_test_arena();

    // Find the main.rs file
    let main_idx = arena
        .iter_files()
        .find(|(_, node)| node.name.as_ref() == "main.rs")
        .map(|(idx, _)| idx)
        .unwrap();

    let path = arena.path_to_string(main_idx);
    assert_eq!(path, "src/main.rs");
}

#[test]
fn test_visibility_mask_extensionless_file_filterable_as_none() {
    use code2prompt_core::common::ext_stats::NO_EXTENSION_KEY;

    let mut arena = Arena::new(PathBuf::from("./"));
    for (path_str, extension) in [("s3", None), ("main.rs", Some("rs".to_string()))] {
        arena.add_file(
            Path::new(path_str),
            FileData {
                extension,
                size: 10,
                mtime: None,
                token_count: Some(1),
                code: Some(Arc::from("x")),
            },
        );
    }
    arena.aggregate_stats();

    let selected = vec![true; arena.len()];
    let s3_idx = arena
        .iter_files()
        .find(|(_, node)| node.name.as_ref() == "s3")
        .map(|(idx, _)| idx)
        .unwrap();

    // Selecting only a real extension hides extensionless files.
    let rs_only: HashSet<&str> = ["rs"].into_iter().collect();
    let mask = VisibilityMask::compute(&arena, &selected, &rs_only);
    assert!(!mask.is_visible(s3_idx));

    // Selecting the "(none)" pseudo-extension makes them visible.
    let with_none: HashSet<&str> = ["rs", NO_EXTENSION_KEY].into_iter().collect();
    let mask = VisibilityMask::compute(&arena, &selected, &with_none);
    assert!(mask.is_visible(s3_idx));
}
