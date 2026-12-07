//! This module encapsulates the logic for counting the tokens in the rendered text.

use anyhow::Result;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

#[cfg(feature = "token_map")]
use anyhow::Context;
#[cfg(feature = "token_map")]
use std::path::{Path, PathBuf};
#[cfg(feature = "token_map")]
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(feature = "token_map")]
use std::time::Duration;
#[cfg(feature = "token_map")]
use tokenizers::{EncodeOptions, Tokenizer};

/// Subdirectory of the application cache directory used for downloaded tokenizers.
#[cfg(feature = "token_map")]
const TOKENIZER_CACHE_SUBDIR: &str = "tokenizers";

/// Upper bound on the size of a tokenizer.json download (largest OpenAI encoding is ~26 MB).
#[cfg(feature = "token_map")]
const MAX_TOKENIZER_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, ValueEnum, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "PascalCase")]
pub enum TokenizerChoice {
    /// For GPT-4o, GPT-4 Turbo, and o1 models.
    #[default]
    #[value(alias = "o200k_base")]
    O200kBase,
    /// For ChatGPT models, text-embedding-ada-002.
    Cl100k,
    /// For Code models, text-davinci-002, text-davinci-003.
    #[value(alias = "p50k_base")]
    P50kBase,
    /// For Edit models like text-davinci-001.
    #[value(alias = "p50k_edit")]
    P50kEdit,
    /// For GPT-3 models like davinci.
    #[value(name = "r50k-base", alias = "r50k_base", alias = "gpt2")]
    R50kBase,
}

impl TokenizerChoice {
    pub fn next(&self) -> Self {
        let variants = Self::value_variants();
        let current_pos = variants.iter().position(|v| v == self).unwrap_or(0);
        let next_pos = (current_pos + 1) % variants.len();
        variants[next_pos]
    }

    pub fn previous(&self) -> Self {
        let variants = Self::value_variants();
        let current_pos = variants.iter().position(|v| v == self).unwrap_or(0);
        // Calculate the previous position, wrapping around correctly.
        let prev_pos = (current_pos + variants.len() - 1) % variants.len();
        variants[prev_pos]
    }
}

impl std::fmt::Display for TokenizerChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenizerChoice::O200kBase => write!(f, "o200k_base"),
            TokenizerChoice::Cl100k => write!(f, "cl100k"),
            TokenizerChoice::P50kBase => write!(f, "p50k_base"),
            TokenizerChoice::P50kEdit => write!(f, "p50k_edit"),
            TokenizerChoice::R50kBase => write!(f, "r50k_base"),
        }
    }
}

/// Location of the Hugging Face `tokenizer.json` used for an encoding.
#[cfg(feature = "token_map")]
#[derive(Debug, Clone, Copy)]
struct TokenizerSource {
    /// Hugging Face Hub repository containing `tokenizer.json`.
    repo: &'static str,
    /// File name inside the tokenizer cache directory.
    file_name: &'static str,
}

#[cfg(feature = "token_map")]
fn tokenizer_source(tokenizer_name: TokenizerChoice) -> TokenizerSource {
    match tokenizer_name {
        // Xenova's tiktoken-to-tokenizers conversions are byte-for-byte compatible
        // with tiktoken's encodings (verified against tiktoken-rs on sample text).
        TokenizerChoice::O200kBase => TokenizerSource {
            repo: "Xenova/gpt-4o",
            file_name: "o200k_base.json",
        },
        TokenizerChoice::Cl100k => TokenizerSource {
            repo: "gugarosa/cl100k_base",
            file_name: "cl100k_base.json",
        },
        // p50k_edit uses the p50k_base vocabulary; only its special tokens differ,
        // and special tokens do not affect normal token counting.
        TokenizerChoice::P50kBase | TokenizerChoice::P50kEdit => TokenizerSource {
            repo: "Xenova/text-davinci-003",
            file_name: "p50k_base.json",
        },
        TokenizerChoice::R50kBase => TokenizerSource {
            repo: "openai-community/gpt2",
            file_name: "r50k_base.json",
        },
    }
}

/// Directory where downloaded tokenizers are cached.
///
/// Uses `C2P_CACHE_DIR` when set, otherwise the platform cache directory under
/// `code2prompt-tui/tokenizers`.
#[cfg(feature = "token_map")]
fn tokenizer_cache_dir() -> Result<PathBuf> {
    let base = std::env::var("C2P_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            dirs::cache_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join(crate::APP_NAME)
        });
    let dir = base.join(TOKENIZER_CACHE_SUBDIR);
    std::fs::create_dir_all(&dir).with_context(|| {
        format!(
            "Failed to create tokenizer cache directory: {}",
            dir.display()
        )
    })?;
    Ok(dir)
}

#[cfg(feature = "token_map")]
fn tokenizer_url(source: TokenizerSource) -> String {
    let endpoint = std::env::var("HF_ENDPOINT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "https://huggingface.co".to_string());
    format!(
        "{}/{}/resolve/main/tokenizer.json",
        endpoint.trim_end_matches('/'),
        source.repo
    )
}

#[cfg(feature = "token_map")]
fn load_tokenizer_file(path: &Path) -> Result<Tokenizer> {
    // Only the canonical 2.0 JSON written to the cache on download is accepted.
    tokenizers::from_json_file(path)
        .map_err(|e| anyhow::anyhow!("Failed to load tokenizer {}: {e}", path.display()))
}

/// Converts legacy (1.0) `tokenizer.json` content into a loaded tokenizer.
#[cfg(feature = "token_map")]
fn canonicalize_tokenizer(raw: &str) -> Result<Tokenizer> {
    let canonical = tokenizers::canonicalize_str(raw)
        .map_err(|e| anyhow::anyhow!("Failed to canonicalize tokenizer JSON: {e}"))?;
    tokenizers::from_json(&canonical)
        .map_err(|e| anyhow::anyhow!("Failed to parse canonical tokenizer JSON: {e}"))
}

/// Atomically writes the compact canonical 2.0 JSON form of a tokenizer.
#[cfg(feature = "token_map")]
fn write_canonical_tokenizer(tokenizer: &Tokenizer, dest: &Path) -> Result<()> {
    use std::io::Write as _;

    let compact = tokenizers::to_json(tokenizer)
        .map_err(|e| anyhow::anyhow!("Failed to serialize canonical tokenizer: {e}"))?;
    let tmp_path = dest.with_file_name(format!(
        "{}.{}.tmp",
        dest.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("tokenizer.json"),
        std::process::id()
    ));

    let result = (|| -> Result<()> {
        let mut file = std::fs::File::create(&tmp_path).with_context(|| {
            format!(
                "Failed to create temporary tokenizer file: {}",
                tmp_path.display()
            )
        })?;
        file.write_all(compact.as_bytes()).with_context(|| {
            format!("Failed to write tokenizer to {}", tmp_path.display())
        })?;
        file.sync_all().ok();
        drop(file);
        std::fs::rename(&tmp_path, dest).or_else(|_| {
            // On Windows rename fails if the destination already exists.
            let _ = std::fs::remove_file(dest);
            std::fs::rename(&tmp_path, dest)
        })?;
        Ok(())
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    result
}

#[cfg(feature = "token_map")]
fn fetch_tokenizer(tokenizer_name: TokenizerChoice, source: TokenizerSource) -> Result<String> {
    use std::io::Read as _;

    let url = tokenizer_url(source);
    eprintln!("Fetching tokenizer '{tokenizer_name}' from {url} (this only happens once)...");
    let response = ureq::get(&url)
        .timeout(Duration::from_secs(120))
        .call()
        .map_err(|e| anyhow::anyhow!("Failed to download tokenizer from {url}: {e}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_TOKENIZER_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| anyhow::anyhow!("Failed while reading tokenizer download from {url}: {e}"))?;
    if bytes.len() as u64 > MAX_TOKENIZER_BYTES {
        return Err(anyhow::anyhow!(
            "Tokenizer download from {url} exceeded the {} byte limit",
            MAX_TOKENIZER_BYTES
        ));
    }
    String::from_utf8(bytes)
        .map_err(|e| anyhow::anyhow!("Tokenizer downloaded from {url} is not valid UTF-8: {e}"))
}

#[cfg(feature = "token_map")]
fn load_tokenizer(tokenizer_name: TokenizerChoice) -> Result<Tokenizer> {
    let source = tokenizer_source(tokenizer_name);
    let dir = tokenizer_cache_dir()?;
    let path = dir.join(source.file_name);

    if path.is_file() {
        match load_tokenizer_file(&path) {
            Ok(tok) => return Ok(tok),
            Err(_) => {
                // Corrupt or truncated cached file: drop it and re-download.
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    let raw = fetch_tokenizer(tokenizer_name, source)?;
    let tokenizer = canonicalize_tokenizer(&raw)
        .with_context(|| format!("Failed to parse downloaded tokenizer for '{tokenizer_name}'"))?;
    if let Err(e) = write_canonical_tokenizer(&tokenizer, &path) {
        eprintln!(
            "warning: could not cache tokenizer at {}: {e:#}",
            path.display()
        );
    }
    Ok(tokenizer)
}

#[cfg(feature = "token_map")]
enum CacheEntry {
    Loaded(Arc<Tokenizer>),
    Failed(Arc<str>),
}

/// Returns the tokenizer for the requested encoding, downloading and caching it on
/// first use.
///
/// No tokenizer data is embedded in the binary: the selected encoding is fetched
/// from Hugging Face Hub into `<cache dir>/tokenizers/<encoding>.json` once and then
/// loaded from disk on subsequent runs. Loaded tokenizers are cached in-process so
/// each encoding is parsed at most once per run; load failures are cached too, so
/// workers don't retry a failing download for every file.
#[cfg(feature = "token_map")]
pub fn get_tokenizer(tokenizer_name: TokenizerChoice) -> Result<Arc<Tokenizer>> {
    use std::collections::HashMap;

    static CACHE: OnceLock<Mutex<HashMap<TokenizerChoice, CacheEntry>>> = OnceLock::new();

    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache
        .lock()
        .map_err(|_| anyhow::anyhow!("Tokenizer cache lock poisoned"))?;
    match guard.get(&tokenizer_name) {
        Some(CacheEntry::Loaded(tok)) => return Ok(Arc::clone(tok)),
        Some(CacheEntry::Failed(msg)) => return Err(anyhow::anyhow!("{msg}")),
        None => {}
    }

    match load_tokenizer(tokenizer_name) {
        Ok(tok) => {
            let tok = Arc::new(tok);
            guard.insert(tokenizer_name, CacheEntry::Loaded(Arc::clone(&tok)));
            Ok(tok)
        }
        Err(err) => {
            let msg: Arc<str> = format!("{err:#}").into();
            guard.insert(tokenizer_name, CacheEntry::Failed(msg));
            Err(err)
        }
    }
}

#[cfg(feature = "token_map")]
fn encode_count(tokenizer: &Tokenizer, text: &str) -> Result<usize> {
    let encodings = tokenizer
        .encode(text, &EncodeOptions::default())
        .wait()
        .map_err(|e| anyhow::anyhow!("Tokenizer failed to encode text: {e}"))?;
    Ok(encodings.first().map(|e| e.ids().len()).unwrap_or(0))
}

#[cfg(feature = "token_map")]
fn warn_fallback(tokenizer_name: TokenizerChoice, err: &anyhow::Error) {
    use std::collections::HashSet;

    static WARNED: OnceLock<Mutex<HashSet<TokenizerChoice>>> = OnceLock::new();
    let warned = WARNED.get_or_init(|| Mutex::new(HashSet::new()));
    let first = warned
        .lock()
        .map(|mut set| set.insert(tokenizer_name))
        .unwrap_or(true);
    if first {
        eprintln!(
            "warning: {err:#}; falling back to an approximate token count (~4 chars/token)."
        );
    }
}

/// Approximate token count used when the real tokenizer is unavailable.
pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    const AVG_CHARS_PER_TOKEN: usize = 4;
    // Return a heuristic count, ensuring it's at least 1 if text is not empty.
    text.chars().count().div_ceil(AVG_CHARS_PER_TOKEN)
}

/// Returns the model information based on the provided encoding.
///
/// # Arguments
///
/// * `encoding` - An optional string specifying the encoding to use for retrieving model information.
///   Supported encodings: "o200k_base", "cl100k" (default).
///
/// # Returns
///
/// * `&'static str` - A string describing the models associated with the specified encoding.
pub fn get_model_info(tokenizer_name: TokenizerChoice) -> &'static str {
    match tokenizer_name {
        TokenizerChoice::O200kBase => "GPT-4o models, o1 models",
        TokenizerChoice::Cl100k => "ChatGPT models, text-embedding-ada-002",
        TokenizerChoice::P50kBase => "Code models, text-davinci-002, text-davinci-003",
        TokenizerChoice::P50kEdit => {
            "Edit models like text-davinci-001, code-davinci-edit-001"
        }
        TokenizerChoice::R50kBase => "GPT-3 models like davinci",
    }
}

/// Counts the tokens in the rendered text using the specified encoding.
///
/// On first use of an encoding the tokenizer file is downloaded from Hugging Face
/// Hub and cached on disk. If it cannot be loaded (for example when offline and not
/// cached yet), a warning is printed once and an approximate count is returned so
/// prompt generation is never blocked by tokenizer availability.
///
/// # Arguments
///
/// * `text` - The text to count tokens for.
/// * `tokenizer_name` - The tokenizer encoding to use for token counting.
///
/// # Returns
///
/// * `usize` - The number of tokens in the text.
#[cfg(feature = "token_map")]
pub fn count_tokens(text: &str, tokenizer_name: TokenizerChoice) -> Result<usize> {
    if text.is_empty() {
        return Ok(0);
    }
    match get_tokenizer(tokenizer_name) {
        Ok(tokenizer) => encode_count(&tokenizer, text),
        Err(err) => {
            warn_fallback(tokenizer_name, &err);
            Ok(estimate_tokens(text))
        }
    }
}

// --- Stub count_tokens for when feature is disabled ---
#[cfg(not(feature = "token_map"))]
pub fn count_tokens(text: &str, _tokenizer_name: TokenizerChoice) -> Result<usize> {
    Ok(estimate_tokens(text))
}
