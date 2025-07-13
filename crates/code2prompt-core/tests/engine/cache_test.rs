use code2prompt_core::engine::cache::sqlite::AsyncSqliteCache;
use std::time::SystemTime;
use tempfile::TempDir;

#[cfg(debug_assertions)]
#[test]
#[should_panic]
fn test_cache_writer_panic_debug() {
    let temp_dir = TempDir::new().unwrap();
    let (cache, handle) = AsyncSqliteCache::new(temp_dir.path()).unwrap();
    handle.send_panic_test();
    drop(cache);
}

#[cfg(not(debug_assertions))]
#[test]
fn test_cache_writer_panic_release() {
    let temp_dir = TempDir::new().unwrap();
    let (cache, handle) = AsyncSqliteCache::new(temp_dir.path()).unwrap();
    handle.send_panic_test();
    // In release builds, the panic should be logged but not re-panicked
    drop(cache);
}

#[test]
fn test_backpressure_stress() {
    let temp_dir = TempDir::new().unwrap();
    let (cache, handle) = AsyncSqliteCache::new(temp_dir.path()).unwrap();
    let mtime = SystemTime::now();

    // Bombard with more inserts than channel capacity to test backpressure
    for i in 0..100 {
        let rel_path = format!("file{}.txt", i);
        let _ = handle.insert_async(&rel_path, mtime, 100, 10, Some("content"));
    }

    // Ensure no panic occurs and cache shuts down gracefully
    drop(cache);
}

#[test]
#[cfg(debug_assertions)] // This test relies on panicking
#[should_panic(expected = "Test panic for cache drop test")]
fn test_cache_drop_handler_propagates_panic() {
    let temp_dir = tempfile::tempdir().unwrap();
    let (owner, handle) = AsyncSqliteCache::new(temp_dir.path()).unwrap();
    handle.send_panic_test();
    // The panic should occur here when `owner` is dropped.
    drop(owner);
}

#[test]
fn test_insert_still_works_after_clear_all() {
    let temp_dir = TempDir::new().unwrap();
    let (cache, handle) = AsyncSqliteCache::new(temp_dir.path()).unwrap();
    let mtime = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);

    handle
        .insert_async("a.txt", mtime, 5, 7, Some("hello"))
        .unwrap();
    assert!(
        handle.load_all_meta_sync().unwrap().contains_key("a.txt"),
        "first insert should be visible"
    );

    // `clear_all` used to DROP the table, leaving the writer thread unable to
    // insert for the rest of the process.
    handle.clear_all_sync().unwrap();
    assert!(handle.load_all_meta_sync().unwrap().is_empty());

    handle
        .insert_async("b.txt", mtime, 5, 9, Some("world"))
        .unwrap();
    assert!(
        handle.load_all_meta_sync().unwrap().contains_key("b.txt"),
        "insert after clear_all must not be silently lost"
    );
    assert!(
        handle
            .get_cached_contents_sync(&["b.txt"])
            .unwrap()
            .contains_key("b.txt")
    );

    drop(cache);
}
