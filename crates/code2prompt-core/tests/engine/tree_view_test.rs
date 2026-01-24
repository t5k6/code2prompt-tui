use code2prompt_core::core::arena::{Arena, FileData};
use code2prompt_core::engine::tree_view::build_tree_view;
use std::path::Path;

fn create_test_arena(root_path: &Path) -> Arena {
    let mut arena = Arena::new(root_path.to_path_buf());

    // Add test files
    let files = vec![
        ("src/main.rs", Some("rs".to_string()), Some(100)),
        ("src/lib.rs", Some("rs".to_string()), Some(80)),
        ("Cargo.toml", Some("toml".to_string()), Some(50)),
        ("src/components/button.rs", Some("rs".to_string()), Some(60)),
    ];

    for (path_str, extension, token_count) in files {
        let file_data = FileData {
            extension,
            size: 1024,
            mtime: None,
            token_count,
            code: None,
        };
        arena.add_file(Path::new(path_str), file_data);
    }

    // Aggregate directory stats
    arena.aggregate_stats();
    arena
}

#[test]
fn test_build_full_tree_view() {
    let root_path = Path::new(".");
    let arena = create_test_arena(root_path);
    let tree_string = build_tree_view(root_path, Some(&arena), None, true).unwrap();

    let expected_parts = [
        "src",
        "└── components",
        "    └── button.rs",
        "lib.rs",
        "main.rs",
        "Cargo.toml",
    ];

    for part in expected_parts {
        assert!(tree_string.contains(part), "Tree missing: '{}'", part);
    }
    // Check for root label
    let canonical_root = root_path
        .canonicalize()
        .expect("Failed to canonicalize root path");
    let root_label =
        code2prompt_core::common::format::format_path_label(root_path, &canonical_root).unwrap();
    assert!(tree_string.starts_with(&root_label));
}

#[test]
fn test_build_flat_tree_view() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let root_path = temp_dir.path().join("my-project");
    std::fs::create_dir(&root_path).unwrap();

    let mut arena = Arena::new(root_path.clone());

    // Add test files in non-alphabetical order to test sorting
    let files = vec![
        ("src/main.rs", Some("rs".to_string())),
        ("b.rs", Some("rs".to_string())),
        ("a.rs", Some("rs".to_string())),
    ];

    for (path_str, extension) in files {
        let file_data = FileData {
            extension,
            size: 512,
            mtime: None,
            token_count: Some(50),
            code: None,
        };
        arena.add_file(Path::new(path_str), file_data);
    }

    arena.aggregate_stats();
    let tree_string = build_tree_view(&root_path, Some(&arena), None, false).unwrap();
    let expected = "my-project\n├── a.rs\n├── b.rs\n└── src/main.rs\n";
    assert_eq!(tree_string, expected);
}
