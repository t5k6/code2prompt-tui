use std::io::{Read, Write};
use std::sync::Arc;
use std::thread;
use std::time::SystemTime;

use anyhow::{Context, Result};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
#[cfg(feature = "logging")]
use tracing::{debug, warn};

use crate::common::HashMap;
use crate::engine::utils::RepoCachePath;

const CACHE_VERSION: u32 = 2;

#[derive(Debug, Clone)]
pub struct CachedMeta {
    pub token_count: usize,
    pub mtime_nanos: i64,
    pub size_bytes: i64,
}

#[derive(Debug)]
pub struct SqliteBackend {
    conn: Connection,
}

/// Message types for cache operations sent to the writer thread
#[derive(Debug)]
pub(crate) enum CacheOperation {
    Insert {
        rel_path: String,
        mtime: SystemTime,
        size: u64,
        tokens: usize,
        /// Gzip-compressed content, produced by `insert_async` on the caller's thread.
        content: Option<Vec<u8>>,
    },
    Lookup {
        rel_path: String,
        mtime: SystemTime,
        size: u64,
        tx: Sender<Result<Option<CachedMeta>>>,
    },
    GetContents {
        rel_paths: Vec<String>,
        tx: Sender<Result<HashMap<String, Arc<str>>>>,
    },
    ClearAll {
        tx: Sender<Result<()>>,
    },
    LoadAllMeta {
        tx: Sender<Result<HashMap<String, CachedMeta>>>,
    },
    Shutdown,
    PanicTest,
}

/// Handle for interacting with the async cache (can be cloned and shared)
#[derive(Debug, Clone)]
pub struct AsyncSqliteCacheHandle {
    tx: Sender<CacheOperation>,
}

/// Owner of the async cache thread (not cloneable, manages thread lifecycle)
#[derive(Debug)]
pub struct AsyncSqliteCache {
    handle: Option<thread::JoinHandle<()>>,
    tx: Sender<CacheOperation>,
}

impl AsyncSqliteCache {
    /// Creates a new async cache with a dedicated writer thread
    /// Returns (owner, handle) where owner manages thread lifecycle and handle is cloneable
    pub fn new(repo_root: &std::path::Path) -> Result<(Self, AsyncSqliteCacheHandle)> {
        let repo_root_buf = repo_root.to_path_buf();
        let (tx, rx) = unbounded();

        // --- Ensure the cache directory exists ---
        let cache_path =
            RepoCachePath::new(repo_root)?.get_cache_file_path("scan_cache", "sqlite")?;
        // Ensure the cache directory exists
        if let Some(parent) = cache_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Spawn the writer thread (it will create its own separate write connection and initialize the DB)
        let repo_root_clone = repo_root_buf.clone();
        let thread_handle = thread::spawn(move || {
            if let Err(e) = Self::writer_thread(&repo_root_clone, rx) {
                #[cfg(feature = "logging")]
                warn!("Cache writer thread error: {}", e);
            }
        });

        let owner = Self {
            handle: Some(thread_handle),
            tx: tx.clone(),
        };

        let cache_handle = AsyncSqliteCacheHandle { tx };

        Ok((owner, cache_handle))
    }

    /// Writer thread that processes cache operations with transaction batching.
    /// Aggressively drains the channel on Insert to batch multiple inserts into
    /// a single SQLite transaction, reducing fsync calls from O(N) to O(N/B).
    fn writer_thread(repo_root: &std::path::Path, rx: Receiver<CacheOperation>) -> Result<()> {
        let mut backend = SqliteBackend::new(repo_root)?;

        while let Ok(op) = rx.recv() {
            match op {
                CacheOperation::Insert {
                    rel_path,
                    mtime,
                    size,
                    tokens,
                    content,
                } => {
                    // Open a transaction and batch multiple inserts
                    let tx = match backend.conn.transaction() {
                        Ok(tx) => tx,
                        Err(e) => {
                            #[cfg(feature = "logging")]
                            debug!("Failed to begin transaction: {}", e);
                            continue;
                        }
                    };

                    // Insert the first item
                    if let Err(e) = Self::execute_insert(
                        &tx,
                        &rel_path,
                        mtime,
                        size,
                        tokens,
                        content.as_deref(),
                    ) {
                        #[cfg(feature = "logging")]
                        debug!("Failed to insert cache entry for {}: {}", rel_path, e);
                    }

                    // Aggressively drain the channel for more inserts to batch
                    let mut batch_size = 1;
                    let mut pending_op: Option<CacheOperation> = None;
                    loop {
                        if batch_size >= 1000 {
                            break;
                        }
                        match rx.try_recv() {
                            Ok(CacheOperation::Insert {
                                rel_path,
                                mtime,
                                size,
                                tokens,
                                content,
                            }) => {
                                if let Err(e) = Self::execute_insert(
                                    &tx,
                                    &rel_path,
                                    mtime,
                                    size,
                                    tokens,
                                    content.as_deref(),
                                ) {
                                    #[cfg(feature = "logging")]
                                    debug!("Failed to insert cache entry for {}: {}", rel_path, e);
                                }
                                batch_size += 1;
                            }
                            Ok(other) => {
                                // Save the non-insert operation for after we commit
                                pending_op = Some(other);
                                break;
                            }
                            Err(_) => {
                                // Channel empty, commit what we have
                                break;
                            }
                        }
                    }

                    // Commit the batch
                    if let Err(e) = tx.commit() {
                        #[cfg(feature = "logging")]
                        debug!("Failed to commit batch: {}", e);
                    }

                    // Handle any pending non-insert operation after commit
                    if let Some(op) = pending_op {
                        if Self::handle_op(&mut backend, op) {
                            break;
                        }
                        // Continue to next iteration of outer loop to handle more operations
                        continue;
                    }
                }
                other => {
                    if Self::handle_op(&mut backend, other) {
                        break;
                    }
                }
            }
        }

        Ok(())
    }

    /// Execute a single insert within a transaction.
    /// Delegates to the shared `do_insert` implementation.
    fn execute_insert(
        tx: &rusqlite::Transaction<'_>,
        rel_path: &str,
        mtime: std::time::SystemTime,
        size: u64,
        tokens: usize,
        content: Option<&[u8]>,
    ) -> Result<()> {
        SqliteBackend::do_insert(tx, rel_path, mtime, size, tokens, content)
    }

    /// Handle non-insert operations (Lookup, GetContents, ClearAll, Shutdown)
    /// Returns true if the thread should exit (Shutdown received)
    fn handle_op(backend: &mut SqliteBackend, op: CacheOperation) -> bool {
        match op {
            CacheOperation::Lookup {
                rel_path,
                mtime,
                size,
                tx,
            } => {
                let result = backend.lookup(&rel_path, mtime, size);
                let _ = tx.send(result);
                false
            }
            CacheOperation::GetContents { rel_paths, tx } => {
                let result = backend.get_cached_contents(&rel_paths);
                let _ = tx.send(result);
                false
            }
            CacheOperation::ClearAll { tx } => {
                let result = backend.clear_all();
                let _ = tx.send(result);
                false
            }
            CacheOperation::LoadAllMeta { tx } => {
                let result = backend.all_meta();
                let _ = tx.send(result);
                false
            }
            CacheOperation::Shutdown => true,
            CacheOperation::PanicTest => panic!("Test panic for cache drop test"),
            CacheOperation::Insert { .. } => {
                // Should not happen, but handle gracefully
                #[cfg(feature = "logging")]
                debug!("Unexpected Insert in handle_op");
                false
            }
        }
    }
}

impl AsyncSqliteCacheHandle {
    /// Sends a cache operation and waits for the response.
    fn send_request<T>(
        &self,
        build_op: impl FnOnce(Sender<Result<T>>) -> CacheOperation,
    ) -> Result<T> {
        let (tx, rx) = bounded(1);
        let op = build_op(tx);
        self.tx
            .send(op)
            .context("Failed to send request to cache thread")?;
        rx.recv()
            .context("Failed to receive response from cache thread")?
    }

    /// Synchronously clears the cache via the writer thread
    pub fn clear_all_sync(&self) -> Result<()> {
        self.send_request(|tx| CacheOperation::ClearAll { tx })
    }

    /// Bulk-loads every cached file's metadata (token count, mtime, size) in a
    /// single query. Used to prefetch the whole metadata map before traversal so
    /// worker threads can resolve cache hits in memory instead of paying a
    /// serialized round trip through the writer thread for every file.
    pub fn load_all_meta_sync(&self) -> Result<HashMap<String, CachedMeta>> {
        self.send_request(|tx| CacheOperation::LoadAllMeta { tx })
    }

    /// Synchronously looks up a file in the cache via the writer thread
    pub fn lookup(
        &self,
        rel_path: &str,
        mtime: SystemTime,
        size: u64,
    ) -> Result<Option<CachedMeta>> {
        let rel_path = rel_path.to_string();
        self.send_request(|tx| CacheOperation::Lookup {
            rel_path,
            mtime,
            size,
            tx,
        })
    }

    /// Asynchronously inserts a file's metadata in the cache.
    ///
    /// Content is gzip-compressed here, on the *calling* thread, so the writer
    /// thread only performs database work and the channel carries compressed
    /// bytes instead of full copies of every file's content.
    pub fn insert_async(
        &self,
        rel_path: &str,
        mtime: SystemTime,
        size: u64,
        tokens: usize,
        content: Option<&str>,
    ) -> Result<()> {
        let compressed_content = content
            .map(|s| {
                let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
                encoder.write_all(s.as_bytes())?;
                encoder.finish()
            })
            .transpose()?;

        let op = CacheOperation::Insert {
            rel_path: rel_path.to_string(),
            mtime,
            size,
            tokens,
            content: compressed_content,
        };

        // With unbounded channel, send only fails if receiver is dropped
        if self.tx.send(op).is_err() {
            #[cfg(feature = "logging")]
            tracing::warn!(
                "Cache writer thread has exited; dropping cache entry for: {}",
                rel_path
            );
        }
        Ok(())
    }

    pub fn get_cached_contents_sync(
        &self,
        rel_paths: &[&str],
    ) -> Result<HashMap<String, Arc<str>>> {
        if rel_paths.is_empty() {
            return Ok(HashMap::default());
        }

        let rel_paths: Vec<String> = rel_paths.iter().map(|p| p.to_string()).collect();
        self.send_request(|tx| CacheOperation::GetContents { rel_paths, tx })
    }

    /// Test helper to send a panic message to the writer thread
    pub fn send_panic_test(&self) {
        self.tx.send(CacheOperation::PanicTest).unwrap();
    }
}

impl Drop for AsyncSqliteCache {
    fn drop(&mut self) {
        // 1. Send shutdown signal (best effort)
        let _ = self.tx.send(CacheOperation::Shutdown);

        // 2. Only attempt to join/unwind if we aren't already crashing.
        // If we are already panicking, we just want to exit as fast as possible
        // to show the user the original error.
        if !std::thread::panicking()
            && let Some(handle) = self.handle.take()
            && let Err(panic_payload) = handle.join()
        {
            #[cfg(feature = "logging")]
            tracing::error!("Cache writer thread panicked: {:?}", panic_payload);

            // Propagate the panic to the main thread so tests can catch it
            std::panic::resume_unwind(panic_payload);
        }
    }
}

impl SqliteBackend {
    /// Opens a connection to the cache DB for a given repository root.
    /// Creates and initializes the DB if needed.
    pub fn new(repo_root: &std::path::Path) -> Result<Self> {
        Self::new_with_flags(repo_root, OpenFlags::default())
    }

    /// Creates a new backend with specific connection flags (e.g., read-only).
    pub fn new_with_flags(repo_root: &std::path::Path, flags: OpenFlags) -> Result<Self> {
        let cache_path =
            RepoCachePath::new(repo_root)?.get_cache_file_path("scan_cache", "sqlite")?;
        let conn = Connection::open_with_flags(&cache_path, flags).with_context(|| {
            format!("Failed to open cache database at {}", cache_path.display())
        })?;

        // Only initialize the database if we have write access
        if !flags.contains(OpenFlags::SQLITE_OPEN_READ_ONLY) {
            // Enable Write-Ahead Logging for better concurrency and performance.
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;

            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS file_cache (
                     path TEXT PRIMARY KEY,
                     mtime_nanos INTEGER NOT NULL,
                     size_bytes  INTEGER NOT NULL,
                     token_count INTEGER NOT NULL,
                     content BLOB,
                     cache_version INTEGER NOT NULL
                 );",
            )?;
        }

        Ok(Self { conn })
    }

    /// Looks up a file in the cache using its path, modification time, and size.
    pub fn lookup(
        &self,
        rel_path: &str,
        mtime: SystemTime,
        size: u64,
    ) -> Result<Option<CachedMeta>> {
        let mtime_nanos = mtime.duration_since(SystemTime::UNIX_EPOCH)?.as_nanos() as i64;

        let res = self
            .conn
            .prepare_cached(
                "SELECT token_count, mtime_nanos, size_bytes FROM file_cache
                 WHERE path = ?1 AND mtime_nanos = ?2 AND size_bytes = ?3 AND cache_version = ?4",
            )?
            .query_row(
                params![rel_path, mtime_nanos, size as i64, CACHE_VERSION],
                |row| {
                    Ok(CachedMeta {
                        token_count: row.get::<_, i64>(0)? as usize,
                        mtime_nanos: row.get(1)?,
                        size_bytes: row.get(2)?,
                    })
                },
            )
            .optional()?; // .optional() gracefully handles no rows found

        Ok(res)
    }

    /// Loads metadata for every cached file in a single query.
    /// Used to prefetch the metadata map consumed by traversal workers.
    pub fn all_meta(&self) -> Result<HashMap<String, CachedMeta>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT path, mtime_nanos, size_bytes, token_count FROM file_cache WHERE cache_version = ?1",
        )?;

        let rows = stmt.query_map(params![CACHE_VERSION], |row| {
            Ok((
                row.get::<_, String>(0)?,
                CachedMeta {
                    token_count: row.get::<_, i64>(3)? as usize,
                    mtime_nanos: row.get(1)?,
                    size_bytes: row.get(2)?,
                },
            ))
        })?;

        let mut map = HashMap::default();
        for row in rows {
            let (path, meta) = row?;
            map.insert(path, meta);
        }
        Ok(map)
    }

    pub fn get_cached_contents(&self, rel_paths: &[String]) -> Result<HashMap<String, Arc<str>>> {
        if rel_paths.is_empty() {
            return Ok(HashMap::default());
        }

        let mut results = HashMap::default();

        const CHUNK_SIZE: usize = 1000;
        for chunk in rel_paths.chunks(CHUNK_SIZE) {
            let params_sql = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT path, content FROM file_cache WHERE path IN ({}) AND content IS NOT NULL AND cache_version = {}",
                params_sql, CACHE_VERSION
            );

            let mut stmt = self.conn.prepare_cached(&sql)?;
            let mut rows = stmt.query(rusqlite::params_from_iter(chunk.iter()))?;

            while let Some(row) = rows.next()? {
                let path: String = row.get(0)?;
                let compressed_bytes: Option<Vec<u8>> = row.get(1)?;

                if let Some(bytes) = compressed_bytes {
                    let mut decoder = GzDecoder::new(&bytes[..]);
                    let mut decompressed_content = String::new();
                    if decoder.read_to_string(&mut decompressed_content).is_ok() {
                        // Store as Arc<str> so callers can share the content with the
                        // arena without copying it a second time.
                        results.insert(path, Arc::from(decompressed_content));
                    }
                }
            }
        }

        Ok(results)
    }

    /// Inserts or updates a file's metadata in the cache.
    pub fn insert(
        &self,
        rel_path: &str,
        mtime: SystemTime,
        size: u64,
        tokens: usize,
        content: Option<&str>,
    ) -> Result<()> {
        let compressed_content = content
            .map(|s| {
                let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
                encoder.write_all(s.as_bytes())?;
                encoder.finish()
            })
            .transpose()?;
        Self::do_insert(
            &self.conn,
            rel_path,
            mtime,
            size,
            tokens,
            compressed_content.as_deref(),
        )
    }

    /// Shared insert implementation used by both `insert()` and `execute_insert()`.
    /// Takes `&Connection` since `rusqlite::Transaction` derefs to `Connection`.
    /// `content` is expected to be pre-gzip-compressed (see `insert_async`).
    fn do_insert(
        conn: &Connection,
        rel_path: &str,
        mtime: SystemTime,
        size: u64,
        tokens: usize,
        content: Option<&[u8]>,
    ) -> Result<()> {
        let mtime_nanos = mtime.duration_since(SystemTime::UNIX_EPOCH)?.as_nanos() as i64;

        conn.prepare_cached(
            "INSERT OR REPLACE INTO file_cache (path, mtime_nanos, size_bytes, token_count, content, cache_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?
        .execute(params![
            rel_path,
            mtime_nanos,
            size as i64,
            tokens as i64,
            content,
            CACHE_VERSION,
        ])?;
        Ok(())
    }

    /// Removes every cached row while keeping the table (and the connection's
    /// prepared statements) valid. Dropping the table here used to leave the
    /// writer thread unable to insert for the rest of the process.
    pub fn clear_all(&self) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM file_cache;")
            .context("Failed to clear file_cache table")?;
        Ok(())
    }
}
