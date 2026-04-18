use std::{path::Path, sync::Arc};

use code2prompt_core::{
    core::arena::{Arena, FileData},
    engine::visibility::VisibilityMask,
};
use std::collections::HashSet;
use tempfile::TempDir;

// Helper to create a test arena
fn create_test_arena(root_path: &Path) -> Arena {
    let mut arena = Arena::new(root_path.to_path_buf());

    let files = vec![
        ("src/main.rs", Some("rs".to_string()), Some(10)),
        ("src/lib.rs", Some("rs".to_string()), Some(10)),
        ("README.md", Some("md".to_string()), Some(10)),
    ];

    for (path_str, extension, token_count) in files {
        let file_data = FileData {
            extension,
            size: 1024,
            mtime: None,
            token_count,
            code: Some(Arc::from("test code")),
        };
        arena.add_file(Path::new(path_str), file_data);
    }

    arena.aggregate_stats();
    arena
}

#[test]
fn test_arena_creation() {
    let temp_dir = TempDir::new().unwrap();
    let arena = create_test_arena(temp_dir.path());

    // Assert basic properties
    assert_eq!(arena.file_count(), 3, "Should have 3 files");
    assert!(
        arena.len() > 3,
        "Arena should have more than 3 nodes (including directories)"
    );

    // Check that root has tokens
    let root = arena.get(0).unwrap();
    assert!(root.token_count() > 0, "Root should have tokens");
}

#[test]
fn test_visibility_mask_creation() {
    let temp_dir = TempDir::new().unwrap();
    let arena = create_test_arena(temp_dir.path());

    // Create a visibility mask with all visible
    let mask = VisibilityMask::all_visible(arena.len());

    // Assert all nodes are visible
    for idx in 0..arena.len() {
        assert!(mask.is_visible(idx), "Node {} should be visible", idx);
    }
}

#[test]
fn test_visibility_mask_compute() {
    let temp_dir = TempDir::new().unwrap();
    let arena = create_test_arena(temp_dir.path());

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
fn test_empty_arena() {
    let temp_dir = TempDir::new().unwrap();
    let root_path = temp_dir.path().to_path_buf();
    let arena = Arena::new(root_path);

    // Assert properties for empty arena
    assert_eq!(arena.file_count(), 0, "Should have no files");
    assert_eq!(arena.len(), 1, "Should have only root node");

    let root = arena.get(0).unwrap();
    assert_eq!(root.token_count(), 0, "Root should have no tokens");
}
