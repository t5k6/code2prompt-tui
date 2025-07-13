mod backend;
pub mod json_file;
#[cfg(feature = "cache")]
pub mod sqlite;

#[cfg(not(feature = "cache"))]
pub mod sqlite {
    use crate::common::HashMap;
    use anyhow::Result;
    use std::sync::Arc;
    use std::time::SystemTime;

    #[derive(Debug, Clone)]
    pub struct AsyncSqliteCacheHandle;

    #[derive(Debug)]
    pub struct CachedMeta {
        pub token_count: usize,
        pub mtime_nanos: i64,
        pub size_bytes: i64,
    }

    impl AsyncSqliteCacheHandle {
        pub fn clear_all_sync(&self) -> Result<()> {
            Ok(())
        }

        pub fn load_all_meta_sync(&self) -> Result<HashMap<String, CachedMeta>> {
            Ok(HashMap::default())
        }

        pub fn lookup(
            &self,
            _rel_path: &str,
            _mtime: SystemTime,
            _size: u64,
        ) -> Result<Option<CachedMeta>> {
            Ok(None)
        }

        pub fn insert_async(
            &self,
            _rel_path: &str,
            _mtime: SystemTime,
            _size: u64,
            _tokens: usize,
            _content: Option<&str>,
        ) -> Result<()> {
            Ok(())
        }

        pub fn get_cached_contents_sync(
            &self,
            _rel_paths: &[&str],
        ) -> Result<HashMap<String, Arc<str>>> {
            Ok(HashMap::default())
        }
    }
}

use std::path::Path;

use crate::Code2PromptConfig;
use anyhow::Result;
use sha2::{Digest, Sha256};

use crate::common::CACHE_VERSION_KEY;

// This version is compiled when the "cache" feature is enabled
#[cfg(feature = "cache")]
use self::{
    backend::CacheBackend,
    json_file::JsonFileBackend,
    sqlite::{AsyncSqliteCache, AsyncSqliteCacheHandle},
};

/// A unified manager for all application caching.
#[cfg(feature = "cache")]
pub struct CacheManager {
    json: JsonFileBackend,
    async_sqlite: Option<(AsyncSqliteCache, AsyncSqliteCacheHandle)>,
}

#[cfg(feature = "cache")]
impl CacheManager {
    /// Creates a new cache manager for a given repository root.
    pub fn new(repo_root: &Path) -> Result<Self> {
        Self::new_with_scan_cache(repo_root, true)
    }

    /// Creates a cache manager, optionally without the SQLite scan cache.
    ///
    /// The JSON cache (TUI selection, template variables) is always created;
    /// the scan cache is only opened when `--cache` is enabled.
    pub fn new_with_scan_cache(repo_root: &Path, enable_scan_cache: bool) -> Result<Self> {
        let async_sqlite = if enable_scan_cache {
            match AsyncSqliteCache::new(repo_root) {
                Ok((owner, handle)) => Some((owner, handle)),
                Err(e) => {
                    #[cfg(feature = "logging")]
                    tracing::warn!("Failed to initialize async cache: {}", e);
                    None
                }
            }
        } else {
            None
        };

        Ok(Self {
            json: JsonFileBackend::new(repo_root)?,
            async_sqlite,
        })
    }

    /// Saves a serializable value to a JSON file with an explicit key.
    pub fn save_json<T: serde::Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.json.save(key, value)
    }

    /// Loads a value from a JSON file using an explicit key.
    pub fn load_json<T: for<'de> serde::Deserialize<'de>>(&self, key: &str) -> Result<Option<T>> {
        self.json.load(key)
    }

    /// Provides access to the async SQLite cache handle if available.
    pub fn async_sqlite(&self) -> Option<&AsyncSqliteCacheHandle> {
        self.async_sqlite.as_ref().map(|(_, handle)| handle)
    }

    /// Clears the entire scan cache (SQLite) and associated metadata (JSON).
    pub fn clear_all_caches(&self) -> Result<()> {
        // 1. Clear the main file scan cache via the async handle
        if let Some((_, handle)) = &self.async_sqlite {
            handle.clear_all_sync()?;
        }

        // 2. Clear the JSON metadata file that tracks the cache version
        self.clear_json(CACHE_VERSION_KEY)?;

        Ok(())
    }

    /// Helper to delete a specific JSON cache file.
    fn clear_json(&self, key: &str) -> Result<()> {
        let path = self.json.get_path_for(key)?;
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        Ok(())
    }
}

// This is a no-op version for builds without the "cache" feature
#[cfg(not(feature = "cache"))]
pub struct CacheManager;

#[cfg(not(feature = "cache"))]
impl CacheManager {
    pub fn new(_repo_root: &Path) -> Result<Self> {
        Ok(Self)
    }
    pub fn new_with_scan_cache(_repo_root: &Path, _enable_scan_cache: bool) -> Result<Self> {
        Ok(Self)
    }
    pub fn save_json<T: serde::Serialize>(&self, _key: &str, _value: &T) -> Result<()> {
        Ok(())
    }
    pub fn load_json<T: for<'de> serde::Deserialize<'de>>(&self, _key: &str) -> Result<Option<T>> {
        Ok(None)
    }
    pub fn async_sqlite(&self) -> Option<&sqlite::AsyncSqliteCacheHandle> {
        None
    }
    pub fn clear_all_caches(&self) -> Result<()> {
        Ok(())
    }
}

pub fn hash_config(config: &Code2PromptConfig) -> String {
    let mut hasher = Sha256::new();

    // Hash only the fields that affect file processing and content
    hasher.update(config.line_numbers.to_string().as_bytes());
    hasher.update(config.no_codeblock.to_string().as_bytes());
    hasher.update(config.tokenizer.to_string().as_bytes());
    hasher.update(config.token_map_enabled.to_string().as_bytes());

    // Use original patterns, but sort them for canonical order
    let mut include_patterns: Vec<&str> =
        config.include_patterns.iter().map(|p| p.as_str()).collect();
    include_patterns.sort_unstable();
    for p in include_patterns {
        hasher.update(p.as_bytes());
    }

    let mut exclude_patterns: Vec<&str> =
        config.exclude_patterns.iter().map(|p| p.as_str()).collect();
    exclude_patterns.sort_unstable();
    for p in exclude_patterns {
        hasher.update(p.as_bytes());
    }

    hex::encode(hasher.finalize())
}
