use anyhow::Result;
use code2prompt_core::domain::config::Code2PromptConfigBuilder;
use code2prompt_core::domain::traverse::process_codebase;
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    process::Command,
    time::SystemTime,
};
use tempfile::tempdir;

// Helper to create test files
fn create_test_file(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = File::create(path)?;
    file.write_all(content.as_bytes())?;
    Ok(())
}

// Helper to get current time for mtime
fn current_time() -> SystemTime {
    SystemTime::now()
}

#[test]
fn test_extension_counts() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    // Create test files
    create_test_file(&root.join("main.rs"), "fn main() {}")?;
    create_test_file(&root.join("lib.py"), "def hello(): pass")?;
    create_test_file(&root.join("README.md"), "# Project")?;
    create_test_file(&root.join("src/module.rs"), "pub fn mod_func() {}")?;
    create_test_file(&root.join("src/utils/helper.py"), "def helper(): pass")?;

    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .exclude_patterns(vec!["*.md".parse()?])
        .build()?;

    // Process in full mode and check extension counts
    let (_arena, ext_counts, _errors) = process_codebase(&cfg, None)?;

    // Extension stats count files (not tokens).
    assert_eq!(ext_counts.get("rs"), Some(&2));
    assert_eq!(ext_counts.get("py"), Some(&2));
    assert!(!ext_counts.contains_key("md"));

    Ok(())
}

#[test]
fn test_directory_style_excludes_match_files() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    create_test_file(&root.join("keep.rs"), "fn kept() {}")?;
    create_test_file(&root.join("target/generated.rs"), "fn generated() {}")?;
    create_test_file(
        &root.join("nested/node_modules/pkg/index.rs"),
        "fn dependency() {}",
    )?;

    // Directory-style patterns (trailing slash) must exclude the whole subtree,
    // both via the walker override and via `FileMatcher`.
    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .exclude_patterns(vec!["target/".parse()?, "nested/node_modules/".parse()?])
        .build()?;

    let (arena, ext_counts, _errors) = process_codebase(&cfg, None)?;
    let files: Vec<String> = arena
        .iter_files()
        .map(|(idx, _)| arena.path_to_string(idx))
        .collect();

    assert_eq!(files, vec!["keep.rs".to_string()]);
    assert_eq!(ext_counts.get("rs"), Some(&1));

    Ok(())
}

#[test]
fn test_full_process_mode() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    create_test_file(&root.join("test.rs"), "fn test() {\n    // comment\n}")?;
    create_test_file(&root.join("empty.txt"), "")?;

    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .build()?;

    let (arena, ext_counts, _errors) = process_codebase(&cfg, None)?;

    // empty.txt is skipped due to 0 size, so only 1 file is expected
    let files: Vec<_> = arena.iter_files().collect();
    assert_eq!(files.len(), 1);
    let (_idx, node) = files[0];
    let path = arena.path_to_string(_idx);
    assert_eq!(path, "test.rs");
    let file_data = node.data.as_file().unwrap();
    assert!(file_data.code.is_some());

    // Check extension count
    assert_eq!(ext_counts.get("rs"), Some(&1));

    Ok(())
}

#[cfg(feature = "git")]
#[test]
fn test_ignore_rules() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    // Initialize git repo for .gitignore to work
    Command::new("git")
        .args(["init"])
        .current_dir(root)
        .output()
        .expect("git init should succeed");

    create_test_file(&root.join(".hidden"), "secret")?;
    create_test_file(&root.join("visible.txt"), "content")?;
    fs::create_dir_all(root.join("excluded_dir"))?;
    create_test_file(&root.join("excluded_dir/file.txt"), "ignore me")?;
    // Create .gitignore in the root
    let mut gitignore = File::create(root.join(".gitignore"))?;
    writeln!(gitignore, "excluded_dir/")?;
    writeln!(gitignore, "*.log")?;
    create_test_file(&root.join("app.log"), "log content")?;

    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .hidden(false)
        .no_ignore(false)
        .build()?;

    let (_arena, ext_counts, _errors) = process_codebase(&cfg, None)?;

    assert_eq!(ext_counts.get("txt"), Some(&1));
    assert!(!ext_counts.contains_key("log"));
    assert_eq!(ext_counts.len(), 1);

    Ok(())
}

#[test]
fn test_file_size_limit() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    // Create a large file (2MB)
    let large_content = "0".repeat(2 * 1024 * 1024);
    create_test_file(&root.join("large.bin"), &large_content)?;

    // Build config
    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .include_patterns(vec!["**/*".parse()?])
        .build()?;

    // Process in full mode
    let (arena, _ext_counts, _errors) = process_codebase(&cfg, None)?;

    // Should not include large file
    assert_eq!(arena.file_count(), 0);

    Ok(())
}

#[test]
fn test_symlink_handling() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    // Create target file
    create_test_file(&root.join("target.txt"), "original")?;

    // Create symlink (platform-specific handling)
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("target.txt"), root.join("link.txt"))?;
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(root.join("target.txt"), root.join("link.txt"))?;

    // Build config with symlink following
    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .follow_symlinks(true)
        .include_patterns(vec!["**/*".parse()?])
        .build()?;

    // Process in full mode
    let (arena, _ext_counts, _errors) = process_codebase(&cfg, None)?;

    // Should include both original and symlink
    let files: Vec<_> = arena
        .iter_files()
        .map(|(_idx, _node)| arena.path_to_string(_idx))
        .collect();
    assert_eq!(files.len(), 2);
    assert!(files.contains(&"target.txt".to_string()));
    assert!(files.contains(&"link.txt".to_string()));

    // Now without following symlinks
    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .follow_symlinks(false)
        .include_patterns(vec!["**/*".parse()?])
        .build()?;

    let (arena, _ext_counts, _errors) = process_codebase(&cfg, None)?;
    let files: Vec<_> = arena
        .iter_files()
        .map(|(_idx, _node)| arena.path_to_string(_idx))
        .collect();
    assert_eq!(files.len(), 1); // Only the symlink itself (as a file) should be included

    Ok(())
}

#[cfg(feature = "token_map")]
#[test]
fn test_cache_handling() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    let file_path = root.join("test.txt");
    create_test_file(&file_path, "content")?;
    let mtime = current_time();
    // Ensure mtime is not too recent to avoid filesystem precision issues
    let mtime = mtime - std::time::Duration::from_secs(10);

    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .cache(true)
        .token_map_enabled(true)
        .build()?;

    let (arena, _ext_counts, _errors) = process_codebase(&cfg, None)?;
    let files: Vec<_> = arena.iter_files().collect();
    assert_eq!(files.len(), 1);
    let (_idx, node) = files[0];
    let token_count = node.data.as_file().unwrap().token_count.unwrap_or(0);
    assert!(token_count > 0);

    // Modify the file content and keep the same mtime (should hit cache since hash is checked)
    let times = std::fs::FileTimes::new().set_modified(mtime);
    std::fs::set_times(&file_path, times)?;

    let (cached_arena, _ext_counts, _errors) = process_codebase(&cfg, None)?;
    let cached_files: Vec<_> = cached_arena.iter_files().collect();
    assert_eq!(cached_files.len(), 1);
    let (_idx, cached_node) = cached_files[0];
    assert_eq!(
        cached_node.data.as_file().unwrap().token_count,
        Some(token_count)
    );

    // Now force cache miss by changing content and mtime
    fs::write(&file_path, "new content")?;
    let new_mtime = mtime + std::time::Duration::from_secs(5);
    let times = std::fs::FileTimes::new().set_modified(new_mtime);
    std::fs::set_times(&file_path, times)?;

    let (reprocessed_arena, _ext_counts, _errors) = process_codebase(&cfg, None)?;
    let reprocessed_files: Vec<_> = reprocessed_arena.iter_files().collect();
    assert_eq!(reprocessed_files.len(), 1);
    let (_idx, reprocessed_node) = reprocessed_files[0];
    let new_token_count = reprocessed_node
        .data
        .as_file()
        .unwrap()
        .token_count
        .unwrap_or(0);
    assert_ne!(new_token_count, token_count);

    Ok(())
}

#[cfg(feature = "token_map")]
#[test]
fn test_token_counting() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    // Create test file
    create_test_file(&root.join("test.rs"), "fn main() {\n    let x = 42;\n}")?;

    // Build config with token_map enabled
    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .token_map_enabled(true)
        .include_patterns(vec!["**/*".parse()?])
        .build()?;

    // Process in full mode
    let (arena, _ext_counts, _errors) = process_codebase(&cfg, None)?;
    let files: Vec<_> = arena.iter_files().collect();
    assert_eq!(files.len(), 1);
    let (_idx, node) = files[0];
    let file_data = node.data.as_file().unwrap();
    assert!(file_data.token_count.is_some());

    // With cl100k, "fn main() {\n    let x = 42;\n}" is 12 tokens.
    assert_eq!(file_data.token_count, Some(12));

    Ok(())
}

#[test]
fn test_empty_directory() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();

    // Build config
    let cfg = Code2PromptConfigBuilder::default()
        .path(root.to_path_buf())
        .include_patterns(vec!["**/*".parse()?])
        .build()?;

    // Process in full mode
    let (arena, ext_counts, _errors) = process_codebase(&cfg, None)?;

    // Should return empty arena and counts
    assert_eq!(arena.file_count(), 0);
    assert!(ext_counts.is_empty());

    Ok(())
}
