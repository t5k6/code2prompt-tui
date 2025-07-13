use anyhow::Result;
use serde::{Serialize, de::DeserializeOwned};

/// Defines the contract for a cache storage backend.
pub trait CacheBackend {
    /// Loads a serializable value from the cache.
    fn load<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>>;

    /// Saves a serializable value to the cache.
    fn save<T: Serialize>(&self, key: &str, value: &T) -> Result<()>;
}
