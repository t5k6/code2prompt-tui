//! Centralized path string operations and normalization utilities.
//!
//! This module provides consistent path-to-string conversion with proper
//! platform-specific normalization (Windows backslash to forward slash).

use std::borrow::Cow;
use std::path::Path;

/// Convert a path to a normalized string representation.
///
/// On Windows, backslashes are converted to forward slashes for consistency
/// with glob patterns and cross-platform compatibility.
///
/// # Examples
///
/// ```
/// use std::path::Path;
/// # use code2prompt_core::common::path_utils::path_to_normalized_string;
///
/// let path = Path::new("src/main.rs");
/// let normalized = path_to_normalized_string(path);
/// assert_eq!(normalized, "src/main.rs");
/// ```
#[inline]
pub fn path_to_normalized_string(path: &Path) -> String {
    let path_str = path.to_string_lossy();
    normalize_path_separators(path_str)
}

/// Normalize path separators in a string.
///
/// On Windows, converts backslashes to forward slashes.
/// On other platforms, returns the string as-is.
///
/// This is useful for glob matching and display consistency.
#[inline]
pub fn normalize_path_separators(path_str: Cow<'_, str>) -> String {
    #[cfg(windows)]
    {
        if path_str.contains('\\') {
            path_str.replace('\\', "/")
        } else {
            path_str.into_owned()
        }
    }

    #[cfg(not(windows))]
    {
        path_str.into_owned()
    }
}

/// Convert a relative path to a normalized string, stripping a prefix if present.
///
/// This is commonly used when working with relative paths in a project.
#[inline]
pub fn relative_path_to_string(path: &Path, base: &Path) -> String {
    let relative = path.strip_prefix(base).unwrap_or(path);
    path_to_normalized_string(relative)
}

/// Write a normalized path to a buffer, avoiding allocations when possible.
///
/// This is optimized for hot-path usage where the same buffer is reused.
/// On Unix systems, this avoids allocations entirely by writing directly.
/// On Windows, only allocates if backslashes are present.
#[inline]
pub fn write_normalized_path_to_buf(path: &Path, buf: &mut String) {
    buf.clear();

    let path_str = path.to_string_lossy();

    #[cfg(windows)]
    {
        if path_str.contains('\\') {
            buf.reserve(path_str.len());
            for ch in path_str.chars() {
                buf.push(if ch == '\\' { '/' } else { ch });
            }
        } else {
            buf.push_str(&path_str);
        }
    }

    #[cfg(not(windows))]
    {
        buf.push_str(&path_str);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_normalize_unix_path() {
        let path = Path::new("src/main.rs");
        let result = path_to_normalized_string(path);
        assert_eq!(result, "src/main.rs");
    }

    #[test]
    #[cfg(windows)]
    fn test_normalize_windows_path() {
        // Simulate Windows path
        let path_str = Cow::Borrowed("src\\main.rs");
        let result = normalize_path_separators(path_str);
        assert_eq!(result, "src/main.rs");
    }

    #[test]
    fn test_relative_path_to_string() {
        let base = PathBuf::from("/home/user/project");
        let full = PathBuf::from("/home/user/project/src/main.rs");
        let result = relative_path_to_string(&full, &base);
        assert_eq!(result, "src/main.rs");
    }
}
