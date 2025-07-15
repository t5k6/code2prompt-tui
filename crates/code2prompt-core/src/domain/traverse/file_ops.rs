use super::{Code2PromptConfig, FileEntry, FileMatcher, MetaMap, Worker};
use crate::core::arena::FileData;
use crate::domain::token::count_tokens;
use content_inspector::{ContentType, inspect};
use ignore::DirEntry;
use std::{fs, path::Path, time::SystemTime};

#[cfg(feature = "logging")]
use tracing::warn;

pub(super) fn handle_entry(
    res: Result<DirEntry, ignore::Error>,
    root: &Path,
    matcher: &FileMatcher,
    cfg: &Code2PromptConfig,
    w: &mut Worker,
    cache: Option<&crate::engine::cache::sqlite::AsyncSqliteCacheHandle>,
    meta_map: Option<&MetaMap>,
) {
    let entry = match res {
        Ok(e) => e,
        Err(e) => {
            #[cfg(feature = "logging")]
            warn!("Walk error: {e}");
            return;
        }
    };

    if !entry.file_type().is_some_and(|ft| ft.is_file()) {
        return;
    }

    let rel_path = entry.path().strip_prefix(root).unwrap_or(entry.path());

    // Normalize once and reuse the worker's buffer for the filter check.
    crate::common::path_utils::write_normalized_path_to_buf(rel_path, &mut w.path_buf);
    if !matcher.is_match_normalized(&w.path_buf) {
        return;
    }

    process_file(entry.path(), rel_path, cfg, w, cache, meta_map);
}

fn process_file(
    path: &Path,
    rel_path: &Path,
    cfg: &Code2PromptConfig,
    w: &mut Worker,
    cache: Option<&crate::engine::cache::sqlite::AsyncSqliteCacheHandle>,
    meta_map: Option<&MetaMap>,
) {
    let metadata = match fs::metadata(path) {
        Ok(md) => md,
        Err(e) => {
            w.report_error(super::TraverseError {
                path: path.to_path_buf(),
                kind: super::TraverseErrorKind::MetadataRead(e.to_string()),
            });
            return;
        }
    };

    if metadata.len() == 0 || metadata.len() > cfg.max_file_size {
        return;
    }

    let mtime = metadata.modified().ok();
    // Assigned on every path that reaches the end of this function (cache hit
    // supplies it, cache miss computes it).
    let token_count: Option<usize>;
    let mut code_arc = None;

    // Resolve cache hits against the metadata map prefetched from SQLite in one
    // query (see `load_all_meta_sync`). This replaces a blocking channel + SQL
    // round trip through the cache writer thread for every single file.
    let cached_tokens: Option<usize> = match (meta_map, mtime) {
        (Some(map), Some(mt)) => {
            crate::common::path_utils::write_normalized_path_to_buf(rel_path, &mut w.path_buf);
            let size = metadata.len() as i64;
            mt.duration_since(SystemTime::UNIX_EPOCH)
                .ok()
                .and_then(|d| {
                    let nanos = d.as_nanos() as i64;
                    map.get(w.path_buf.as_str())
                        .filter(|m| m.mtime_nanos == nanos && m.size_bytes == size)
                        .map(|m| m.token_count)
                        // 0 means "count unknown" (a real file always has >= 1 token),
                        // so force a recount instead of trusting it.
                        .filter(|tokens| *tokens > 0)
                })
        }
        _ => None,
    };

    if let Some(tokens) = cached_tokens {
        token_count = Some(tokens);
    } else {
        // Cache miss: read the whole file in one shot (single open/read/close,
        // single allocation, no buffer growth or double copying).
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                w.report_error(super::TraverseError {
                    path: path.to_path_buf(),
                    kind: super::TraverseErrorKind::ReadError(e.to_string()),
                });
                return;
            }
        };

        if bytes.is_empty() {
            return;
        } // Empty file

        // Use content_inspector on the first 8 KiB to check for binary content
        // (handles UTF-16/32, null bytes etc.)
        if inspect(&bytes[..bytes.len().min(8192)]) == ContentType::BINARY {
            #[cfg(feature = "logging")]
            tracing::debug!("Skipping binary file: {}", path.display());
            return;
        }

        // Decode to text: valid UTF-8 takes the zero-copy fast path;
        // anything else (UTF-16, Latin-1, Shift-JIS, ...) is detected and
        // transcoded instead of being dropped as invalid UTF-8. A leading
        // BOM is stripped in both paths.
        let processor = crate::domain::file_processor::get_processor_for_extension(
            path.extension().and_then(|e| e.to_str()),
            &cfg.file_processors,
        );
        let code = processor.process(&bytes, path);
        if code.is_empty() {
            return;
        } // Empty after BOM strip (BOM-only file)

        // Tokenize every newly read file. The per-file count is part of the
        // cached metadata and of the template/JSON context, so it must not depend
        // on whether the token map view happens to be enabled for this run.
        token_count = count_tokens(&code, cfg.tokenizer).ok();

        code_arc = Some(code.into());

        if let (Some(c), Some(mt)) = (cache, mtime) {
            crate::common::path_utils::write_normalized_path_to_buf(rel_path, &mut w.path_buf);
            // gzip compression happens on this worker thread inside insert_async,
            // keeping the cache writer thread focused on database work. A missing
            // count is stored as 0, which reads back as "unknown" and forces a
            // recount on the next run.
            let _ = c.insert_async(
                &w.path_buf,
                mt,
                metadata.len(),
                token_count.unwrap_or(0),
                code_arc.as_deref().map(|s: &str| s), // deref Arc<str> -> &str
            );
        }
    }

    let file_data = FileData {
        extension: path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase()),
        size: metadata.len(),
        mtime,
        token_count,
        code: code_arc,
    };

    let file_entry = FileEntry {
        rel_path: rel_path.to_path_buf(),
        file_data,
    };

    w.ext_agg.add(file_entry.file_data.extension.as_deref());
    w.files.push(file_entry);

    if w.files.len() >= 128 {
        w.flush_files();
    }
}

