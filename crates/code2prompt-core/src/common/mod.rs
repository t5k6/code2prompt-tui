pub mod code;
pub mod dbg;
pub mod ext_stats;
pub mod format;
pub mod path_utils;

pub const CACHE_VERSION_KEY: &str = "cache_metadata_v1";
pub const CACHE_KEY_LAST_SELECTION: &str = "last_selection";
pub const CACHE_KEY_TEMPLATE_VARS: &str = "template_variables";

pub use path_utils::{path_to_normalized_string, relative_path_to_string};
pub use rustc_hash::FxHashMap as HashMap;

pub fn merge_usize(into: &mut HashMap<String, usize>, from: HashMap<String, usize>) {
    for (k, v) in from {
        *into.entry(k).or_default() += v;
    }
}

/// Case-insensitive, allocation-free name comparison.
///
/// Used by every sort that wants `NameAsc`/`NameDesc` ordering; the previous
/// `to_lowercase()`-inside-the-comparator approach allocated two `String`s per
/// comparison.
pub fn cmp_name_ci(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

pub fn build_globset(patterns: &[glob::Pattern]) -> anyhow::Result<globset::GlobSet> {
    let mut b = globset::GlobSetBuilder::new();
    for p in patterns {
        b.add(globset::Glob::new(p.as_str())?);
    }
    Ok(b.build()?)
}

/// Normalizes a user-supplied exclusion pattern.
///
/// Excludes are matched against file paths, so a directory-style pattern such as
/// `target/` would only ever match the literal string `target/`. Rewriting it to
/// `target/**` makes it match every file inside that directory.
pub fn normalize_exclude_pattern(pattern: &str) -> String {
    if pattern.len() > 1 && pattern.ends_with('/') {
        format!("{pattern}**")
    } else {
        pattern.to_string()
    }
}

/// Returns the directory prefix of a literal directory exclusion pattern.
///
/// `target/` and `target/**` both yield `target`; patterns containing glob
/// metacharacters or an empty prefix yield `None`. The result is used to prune
/// whole subtrees in the directory walker so excluded trees are never visited.
pub fn directory_exclude_prefix(pattern: &str) -> Option<&str> {
    let prefix = pattern
        .strip_suffix("/**")
        .or_else(|| pattern.strip_suffix('/'))?;
    if prefix.is_empty()
        || prefix
            .chars()
            .any(|c| matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | '!'))
    {
        return None;
    }
    Some(prefix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_patterns_are_rewritten_for_file_paths() {
        assert_eq!(normalize_exclude_pattern("target/"), "target/**");
        assert_eq!(
            normalize_exclude_pattern("node_modules/"),
            "node_modules/**"
        );
        assert_eq!(normalize_exclude_pattern("*.exe"), "*.exe");
        assert_eq!(
            normalize_exclude_pattern("src/**/gen/*.rs"),
            "src/**/gen/*.rs"
        );
        assert_eq!(normalize_exclude_pattern("/"), "/");
    }

    #[test]
    fn only_literal_directory_patterns_are_prunable() {
        assert_eq!(directory_exclude_prefix("target/"), Some("target"));
        assert_eq!(directory_exclude_prefix("target/**"), Some("target"));
        assert_eq!(directory_exclude_prefix("build/out/"), Some("build/out"));
        assert_eq!(directory_exclude_prefix("**/target/"), None);
        assert_eq!(directory_exclude_prefix("*.exe"), None);
    }
}
