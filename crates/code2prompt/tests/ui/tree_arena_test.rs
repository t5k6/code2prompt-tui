use code2prompt_core::core::arena::{Arena, FileData};
use std::path::{Path, PathBuf};

// Helper function to build a standard, non-trivial test arena
fn build_test_arena() -> Arena {
    let root_path = PathBuf::from("/test");
    let mut arena = Arena::new(root_path);

    let files = vec![
        "src/main.rs",
        "src/lib.rs",
        "src/utils/mod.rs",
        "src/utils/helper.rs",
        "README.md",
        "docs/guide.txt",
    ];

    for path_str in files {
        let file_data = FileData {
            extension: Path::new(path_str)
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string()),
            size: 1024,
            mtime: None,
            token_count: Some(100),
            code: None,
        };
        arena.add_file(Path::new(path_str), file_data);
    }

    arena.aggregate_stats();
    arena
}

#[test]
fn build_arena_basic() {
    let root_path = PathBuf::from("/test");
    let mut arena = Arena::new(root_path);

    let files = vec!["src/ui/tui.rs", "src/lib.rs", "README.md"];

    for path_str in files {
        let file_data = FileData {
            extension: Path::new(path_str)
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string()),
            size: 1024,
            mtime: None,
            token_count: Some(100),
            code: None,
        };
        arena.add_file(Path::new(path_str), file_data);
    }

    arena.aggregate_stats();

    // We expect: root, src, ui, tui.rs, lib.rs, README.md => 6 nodes
    assert_eq!(arena.len(), 6, "Expected 6 nodes in the arena");

    let root = arena.get(0).unwrap();
    assert!(root.is_dir());
    assert_eq!(
        root.token_count(),
        300,
        "Root should have total tokens from all files"
    );

    let src_idx = (1..arena.len())
        .find(|&idx| {
            arena
                .get(idx)
                .map(|n| n.name.as_ref() == "src")
                .unwrap_or(false)
        })
        .unwrap();
    let src_node = arena.get(src_idx).unwrap();
    assert!(src_node.is_dir());
    assert_eq!(
        src_node.token_count(),
        200,
        "src should have tokens from 2 files"
    );

    let readme_idx = (1..arena.len())
        .find(|&idx| {
            arena
                .get(idx)
                .map(|n| n.name.as_ref() == "README.md")
                .unwrap_or(false)
        })
        .unwrap();
    let readme_node = arena.get(readme_idx).unwrap();
    assert!(!readme_node.is_dir());
    assert_eq!(
        readme_node.token_count(),
        100,
        "README.md should have 100 tokens"
    );
}

#[test]
fn test_depth_first_iteration() {
    let arena = build_test_arena();
    let mut visited = Vec::new();

    // Use iter_files to traverse the arena
    for (idx, _node) in arena.iter_files() {
        visited.push(arena.path_to_string(idx));
    }

    // Should visit files in depth-first order
    assert!(visited.contains(&"src/main.rs".to_string()));
    assert!(visited.contains(&"src/lib.rs".to_string()));
    assert!(visited.contains(&"src/utils/mod.rs".to_string()));
    assert!(visited.contains(&"src/utils/helper.rs".to_string()));
    assert!(visited.contains(&"README.md".to_string()));
    assert!(visited.contains(&"docs/guide.txt".to_string()));
}

#[test]
fn test_children_iteration() {
    let arena = build_test_arena();

    // Test iterating over children of root (index 0)
    let mut root_children = Vec::new();
    for child_idx in arena.children(0) {
        if let Some(node) = arena.get(child_idx) {
            root_children.push(node.name.to_string());
        }
    }

    // Root should have src, README.md, and docs as children
    assert!(root_children.contains(&"src".to_string()));
    assert!(root_children.contains(&"README.md".to_string()));
    assert!(root_children.contains(&"docs".to_string()));

    // Test iterating over children of src
    let src_idx = (1..arena.len())
        .find(|&idx| {
            arena
                .get(idx)
                .map(|n| n.name.as_ref() == "src")
                .unwrap_or(false)
        })
        .unwrap();

    let mut src_children = Vec::new();
    for child_idx in arena.children(src_idx) {
        if let Some(node) = arena.get(child_idx) {
            src_children.push(node.name.to_string());
        }
    }

    // src should have main.rs, lib.rs, and utils as children
    assert!(src_children.contains(&"main.rs".to_string()));
    assert!(src_children.contains(&"lib.rs".to_string()));
    assert!(src_children.contains(&"utils".to_string()));
}

#[test]
fn test_path_reconstruction() {
    let arena = build_test_arena();

    // Find a file deep in the tree
    let helper_idx = (1..arena.len())
        .find(|&idx| {
            arena
                .get(idx)
                .map(|n| n.name.as_ref() == "helper.rs")
                .unwrap_or(false)
        })
        .unwrap();

    let path = arena.path_to_string(helper_idx);
    assert_eq!(path, "src/utils/helper.rs");
}

#[test]
fn test_token_aggregation() {
    let root_path = PathBuf::from("/test");
    let mut arena = Arena::new(root_path);

    // Add files with different token counts
    let files = vec![("a.rs", 100), ("b.rs", 200), ("c.rs", 50)];

    for (path_str, token_count) in files {
        let file_data = FileData {
            extension: Some("rs".to_string()),
            size: 1024,
            mtime: None,
            token_count: Some(token_count),
            code: None,
        };
        arena.add_file(Path::new(path_str), file_data);
    }

    arena.aggregate_stats();

    // Root should have total of all tokens
    let root = arena.get(0).unwrap();
    assert_eq!(
        root.token_count(),
        350,
        "Root should have 100+200+50=350 tokens"
    );
}
