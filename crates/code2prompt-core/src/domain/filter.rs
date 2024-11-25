//! This module contains the logic for filtering files based on include and exclude patterns.
use anyhow::Result;
use globset::GlobSet;
use std::path::{Path, PathBuf};

use crate::common::normalize_exclude_pattern;
use crate::domain::config::Code2PromptConfig;

pub struct FileMatcher {
    include: GlobSet,
    exclude: GlobSet,
    include_priority: bool,
    root_path: PathBuf,
}

impl FileMatcher {
    /// Creates a new FileMatcher from the application's configuration.
    pub fn new(config: &Code2PromptConfig) -> Result<Self> {
        // Directory-style excludes (`target/`) must be rewritten to match file
        // paths (`target/**`); see `normalize_exclude_pattern`.
        let mut exclude_builder = globset::GlobSetBuilder::new();
        for pattern in &config.exclude_patterns {
            let normalized = normalize_exclude_pattern(pattern.as_str());
            exclude_builder.add(globset::Glob::new(&normalized)?);
        }
        let exclude = exclude_builder.build()?;

        Ok(Self {
            include: crate::common::build_globset(&config.include_patterns)?,
            exclude,
            include_priority: config.include_priority,
            // Store a canonicalized root path to ensure consistent prefix stripping
            root_path: config.path.canonicalize()?,
        })
    }

    /// Determines if a given path should be included based on the matcher's rules.
    pub fn is_match(&self, path: &Path) -> bool {
        if self.include.is_empty() && self.exclude.is_empty() {
            return true;
        }

        // Use centralized path normalization
        let normalized_path = crate::common::relative_path_to_string(path, &self.root_path);
        self.is_match_normalized(&normalized_path)
    }

    /// Same as [`is_match`](Self::is_match), but takes an already-normalized path
    /// so hot loops can reuse a scratch buffer instead of allocating per file.
    pub fn is_match_normalized(&self, normalized_path: &str) -> bool {
        if self.include.is_empty() && self.exclude.is_empty() {
            return true;
        }

        // Distinguish between explicit and implicit inclusion
        // This fixes Bug #3: include_priority should only apply to explicit includes
        let explicit_include = !self.include.is_empty() && self.include.is_match(normalized_path);
        let implicit_include = self.include.is_empty();

        let is_excluded = self.exclude.is_match(normalized_path);

        // Handle explicit inclusion first
        if explicit_include {
            if is_excluded {
                // Conflict: both included and excluded
                // Use include_priority to resolve
                return self.include_priority;
            }
            // Explicitly included, no conflict
            return true;
        }

        // Not explicitly included
        if is_excluded {
            // Excluded and not explicitly included
            return false;
        }

        // Not explicitly included, not excluded
        // Return the implicit inclusion state
        // (true if no include patterns, false if patterns exist but didn't match)
        implicit_include
    }
}
