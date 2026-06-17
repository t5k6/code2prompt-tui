#[cfg(feature = "tui")]
use code2prompt_core::core::arena::{Arena, FileData};
#[cfg(feature = "tui")]
use code2prompt::ui::tui::panes::tree_pane::TreePane;
#[cfg(feature = "tui")]
use code2prompt::ui::tui::state::TreeViewState;
#[cfg(feature = "tui")]
use std::path::{Path, PathBuf};

#[cfg(feature = "tui")]
fn create_test_arena() -> Arena {
    let root_path = PathBuf::from("/test");
    let mut arena = Arena::new(root_path);

    // Add test files
    let files = vec![
        ("src/main.rs", Some("rs".to_string())),
        ("src/lib.rs", Some("rs".to_string())),
        ("src/ui/tui.rs", Some("rs".to_string())),
        ("README.md", Some("md".to_string())),
    ];

    for (path_str, extension) in files {
        let file_data = FileData {
            extension,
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

#[cfg(feature = "tui")]
#[test]
fn test_get_selected_paths_with_nesting() {
    let arena = create_test_arena();
    let mut view_state = TreeViewState::new(arena.len());

    // Find the 'src' node index
    let src_node_idx = (1..arena.len())
        .find(|&idx| {
            arena
                .get(idx)
                .map(|n| n.name.as_ref() == "src")
                .unwrap_or(false)
        })
        .expect("src node should exist");

    // Select the 'src' node
    view_state.set_selected(src_node_idx, true);

    let pane = TreePane::new(None);

    let selected_paths = pane.get_selected_paths(&arena, &view_state);

    // Should return the 'src' path (absolute path)
    assert_eq!(selected_paths.len(), 1, "Should have one selected path");
    assert_eq!(
        selected_paths[0],
        PathBuf::from("/test/src"),
        "Should return the 'src' path"
    );
}

#[cfg(feature = "tui")]
#[test]
fn test_fxhashset_selected_nodes() {
    let mut arena = create_test_arena();
    let mut view_state = TreeViewState::new(arena.len());

    // Create TreePane
    let mut pane = TreePane::new(None);
    let ext_set = rustc_hash::FxHashSet::default();
    pane.rebuild_visible_from_str_set(&arena, &view_state, &ext_set);

    // Initially no nodes should be selected
    assert!(pane.get_selected_node_indices(&view_state).is_empty());

    // Select the first visible node (should be "src" directory)
    pane.cursor = 0;
    pane.toggle_current_selection(&mut arena, &mut view_state);

    // Now we should have multiple selected nodes (src and all its descendants)
    // The new behavior selects all descendants when selecting a directory
    let selected_indices = pane.get_selected_node_indices(&view_state);
    // src, src/main.rs, src/lib.rs, src/ui, src/ui/tui.rs = 5 nodes
    assert_eq!(selected_indices.len(), 5);

    // Test the iterator method
    let iter_count = pane.get_selected_node_indices(&view_state).len();
    assert_eq!(iter_count, 5);

    // Toggle again to deselect
    pane.toggle_current_selection(&mut arena, &mut view_state);

    // Should be empty again
    assert!(pane.get_selected_node_indices(&view_state).is_empty());
}
