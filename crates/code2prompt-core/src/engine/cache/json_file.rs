use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Serialize, de::DeserializeOwned};

use super::backend::CacheBackend;
use crate::engine::utils::RepoCachePath;

pub struct JsonFileBackend {
    repo_path_handler: RepoCachePath,
}

impl JsonFileBackend {
    pub fn new(repo_path: &Path) -> Result<Self> {
        Ok(Self {
            repo_path_handler: RepoCachePath::new(repo_path)?,
        })
    }

    /// Helper to get the full path for a key.
    pub fn get_path_for(&self, key: &str) -> Result<PathBuf> {
        self.repo_path_handler.get_cache_file_path(key, "json.gz")
    }
}

impl CacheBackend for JsonFileBackend {
    /// Loads a value from a gzipped JSON file.
    fn load<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let path = self.get_path_for(key)?;
        if !path.exists() {
            return Ok(None);
        }

        let compressed_bytes = std::fs::read(&path)
            .with_context(|| format!("Failed to read cache file: {}", path.display()))?;

        let mut decoder = GzDecoder::new(&compressed_bytes[..]);
        let mut content = String::new();
        decoder.read_to_string(&mut content)?;

        let item = serde_json::from_str(&content)
            .with_context(|| format!("Failed to parse JSON from cache file: {}", path.display()))?;

        Ok(Some(item))
    }

    /// Saves a value to a gzipped JSON file.
    fn save<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let path = self.get_path_for(key)?;
        let parent_dir = path
            .parent()
            .context("Cache path has no parent directory")?;
        std::fs::create_dir_all(parent_dir)?;

        let json_content = serde_json::to_string_pretty(value)?;

        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(json_content.as_bytes())?;
        let compressed_content = encoder.finish()?;

        std::fs::write(&path, compressed_content)
            .with_context(|| format!("Failed to write cache file: {}", path.display()))?;

        Ok(())
    }
}
