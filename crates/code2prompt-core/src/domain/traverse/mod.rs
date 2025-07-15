mod file_ops;
mod worker;

use anyhow::{Context, Result};
use ignore::{WalkBuilder, WalkState};

use std::sync::Arc;
#[cfg(feature = "logging")]
use tracing::{instrument, warn};

use crate::common::{HashMap, directory_exclude_prefix, merge_usize};
use crate::core::arena::{Arena, FileData};
use crate::domain::config::Code2PromptConfig;
use crate::domain::filter::FileMatcher;
use crate::engine::cache::sqlite::CachedMeta;

use self::file_ops::handle_entry;
use self::worker::Worker;

/// Returns the populated Arena, extension count map, and any errors encountered.
pub type TraverseResult = (Arena, HashMap<String, usize>, Vec<TraverseError>);

/// In-memory snapshot of the SQLite cache metadata, prefetched once per scan.
pub type MetaMap = HashMap<String, CachedMeta>;

#[derive(Debug)]
struct FileEntry {
    rel_path: std::path::PathBuf,
    file_data: FileData,
}

/// Message passed from workers to the main thread.
enum Batch {
    Files(Vec<FileEntry>),
    Ext(HashMap<String, usize>),
    Error(TraverseError),
}

/// Errors encountered during file traversal
#[derive(Debug, Clone)]
pub struct TraverseError {
    pub path: std::path::PathBuf,
    pub kind: TraverseErrorKind,
}

#[derive(Debug, Clone)]
pub enum TraverseErrorKind {
    MetadataRead(String),
    FileRead(String),
    InvalidUtf8,
    ReadError(String),
}

/// Directory-only exclude patterns are turned into walker overrides so that
/// excluded trees (`target/`, `node_modules/`, ...) are never descended into.
/// Only literal prefixes are pruned; glob patterns are left to `FileMatcher`.
fn build_walk_overrides(
    cfg: &Code2PromptConfig,
    root: &std::path::Path,
) -> Option<ignore::overrides::Override> {
    let mut builder = ignore::overrides::OverrideBuilder::new(root);
    let mut any = false;

    for pattern in &cfg.exclude_patterns {
        let Some(prefix) = directory_exclude_prefix(pattern.as_str()) else {
            continue;
        };
        let prefix = prefix.trim_start_matches("./").trim_end_matches('/');
        if prefix.is_empty() {
            continue;
        }
        if let Err(e) = builder.add(&format!("!{prefix}/")) {
            #[cfg(feature = "logging")]
            warn!("Ignoring invalid directory exclude '{prefix}': {e}");
            continue;
        }
        any = true;
    }

    if !any {
        return None;
    }

    match builder.build() {
        Ok(overrides) => Some(overrides),
        Err(e) => {
            #[cfg(feature = "logging")]
            warn!("Failed to build walker overrides ({e}); falling back to path matching");
            None
        }
    }
}

#[cfg_attr(feature = "logging", instrument(skip(cfg, cache), fields(path = %cfg.path.display())))]
pub fn process_codebase(
    cfg: &Code2PromptConfig,
    cache: Option<&crate::engine::cache::sqlite::AsyncSqliteCacheHandle>,
) -> Result<TraverseResult> {
    let matcher = Arc::new(FileMatcher::new(cfg)?);

    let root = cfg
        .path
        .canonicalize()
        .with_context(|| format!("Failed to canonicalize {}", cfg.path.display()))?;

    // Clone the handle for the worker threads if it exists
    let cache_handle = cache.map(|h| Arc::new(h.clone()));

    // Prefetch the whole cache metadata map with a single query. Workers then
    // resolve cache hits against this immutable in-memory map, instead of each
    // file paying a blocking channel + SQL round trip through the writer thread.
    let meta_map: Option<Arc<MetaMap>> = cache.map(|c| match c.load_all_meta_sync() {
        Ok(map) => Arc::new(map),
        Err(e) => {
            #[cfg(feature = "logging")]
            warn!("Failed to prefetch cache metadata ({e}); scanning without cache hits");
            Arc::new(MetaMap::default())
        }
    });

    // Wrap config in Arc once, avoiding clone in the closure
    let cfg_arc = Arc::new(cfg.clone());

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let (tx, rx) = crossbeam_channel::bounded::<Batch>(threads * 4);

    let tx_walk = tx.clone();
    let cfg_walk = Arc::clone(&cfg_arc);
    let matcher_walk = Arc::clone(&matcher);
    let cache_walk = cache_handle.clone();
    let meta_walk = meta_map.clone();
    let root_walk = root.clone();
    let walk_thread = std::thread::Builder::new()
        .name("code2prompt-walk".into())
        .spawn(move || {
            let mut walker = WalkBuilder::new(&root_walk);
            walker
                .follow_links(cfg_walk.follow_symlinks)
                .hidden(!cfg_walk.hidden)
                .git_ignore(!cfg_walk.no_ignore);

            if let Some(overrides) = build_walk_overrides(&cfg_walk, &root_walk) {
                walker.overrides(overrides);
            }

            walker.build_parallel().run(|| {
                let tx = tx_walk.clone();
                let cfg = Arc::clone(&cfg_walk);
                let matcher = Arc::clone(&matcher_walk);
                let root = root_walk.clone();
                let cache = cache_walk.clone();
                let meta_map = meta_walk.clone();

                let mut w = Worker::new(tx);

                Box::new(move |res| {
                    handle_entry(
                        res,
                        &root,
                        &matcher,
                        &cfg,
                        &mut w,
                        cache.as_deref(),
                        meta_map.as_deref(),
                    );
                    WalkState::Continue
                })
            });
        })
        .context("Failed to spawn directory traversal thread")?;

    drop(tx);

    let mut arena = Arena::new(root.clone());
    // Pre-allocate for typical extension counts (32 common extensions)
    let mut ext_cnt = HashMap::with_capacity_and_hasher(32, Default::default());
    let mut errors = Vec::new();

    // Loop Fusion: Consume batches and insert into Arena immediately.
    // This prevents allocating a massive temporary Vec<FileEntry>.
    while let Ok(batch) = rx.recv() {
        match batch {
            Batch::Files(files) => {
                for entry in files {
                    arena.add_file(&entry.rel_path, entry.file_data);
                }
            }
            Batch::Ext(m) => merge_usize(&mut ext_cnt, m),
            Batch::Error(err) => {
                #[cfg(feature = "logging")]
                warn!("Traverse error: {} - {:?}", err.path.display(), err.kind);
                errors.push(err);
            }
        }
    }

    if let Err(_panic) = walk_thread.join() {
        anyhow::bail!(
            "Directory traversal thread panicked while scanning {}",
            root.display()
        );
    }

    // Calculate directory tokens by bubbling up from leaves
    arena.aggregate_stats();

    // Clear the transient construction cache to free memory
    arena.clear_construction_cache();

    Ok((arena, ext_cnt, errors))
}
