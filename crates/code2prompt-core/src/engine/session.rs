//! Stateful session facade over traversal, selection and rendering.
//!
//! [`Code2PromptSession`] owns the configuration clone, the user
//! [`SelectionEngine`], and the loaded arena between `load_codebase()` and
//! `render()`, so callers (CLI controller, TUI rescan loop, future SDK
//! bindings) share one lifecycle instead of re-wiring
//! traverse → sort → mask → renderer by hand:
//!
//! ```text
//! let mut session = Code2PromptSession::new(config, cache_handle);
//! session.select_file("src/main.rs");
//! session.load_codebase()?;
//! let outcome = session.generate_prompt(tpl, "default", git_options, &vars)?;
//! ```
//!
//! Selection actions persist across [`reload`](Code2PromptSession::reload)
//! (they are path-based and config-independent); call
//! [`clear_user_actions`](Code2PromptSession::clear_user_actions) to reset.

use std::cmp::Ordering;

use anyhow::{anyhow, Result};
use serde_json::Value;

use crate::common::HashMap;
use crate::core::arena::{Arena, Node};
use crate::domain::{
    config::Code2PromptConfig,
    model::FileSortMethod,
    traverse::{TraverseError, process_codebase},
};
use crate::engine::{
    cache::sqlite::AsyncSqliteCacheHandle,
    renderer::{GitOptions, RenderOutcome, Renderer},
    selection::SelectionEngine,
    visibility::VisibilityMask,
};

/// A stateful code2prompt session: config + selection + loaded codebase.
pub struct Code2PromptSession<'a> {
    config: Code2PromptConfig,
    /// Explicit user selection actions, resolved over an all-visible base
    /// by [`visibility_mask`](Self::visibility_mask).
    pub selection: SelectionEngine,
    cache: Option<&'a AsyncSqliteCacheHandle>,
    arena: Option<Arena>,
    ext_counts: HashMap<String, usize>,
    errors: Vec<TraverseError>,
}

impl<'a> Code2PromptSession<'a> {
    pub fn new(
        config: Code2PromptConfig,
        cache: Option<&'a AsyncSqliteCacheHandle>,
    ) -> Self {
        Self {
            config,
            selection: SelectionEngine::new(),
            cache,
            arena: None,
            ext_counts: HashMap::default(),
            errors: Vec::new(),
        }
    }

    pub fn config(&self) -> &Code2PromptConfig {
        &self.config
    }

    pub fn arena(&self) -> Option<&Arena> {
        self.arena.as_ref()
    }

    pub fn arena_mut(&mut self) -> Option<&mut Arena> {
        self.arena.as_mut()
    }

}

impl<'a> Code2PromptSession<'a> {
    /// Records an explicit include for `path` (file or directory subtree).
    pub fn select_file(&mut self, path: &str) -> &mut Self {
        self.selection.include(path);
        self
    }

    /// Records an explicit exclude for `path` (file or directory subtree).
    pub fn deselect_file(&mut self, path: &str) -> &mut Self {
        self.selection.exclude(path);
        self
    }

    /// Flips the effective selection of `path` (resolved over the
    /// all-visible batch base plus existing user actions).
    pub fn toggle_file(&mut self, path: &str) -> &mut Self {
        let currently = self.selection.is_selected(path, true);
        self.selection.toggle(path, currently);
        self
    }

    pub fn clear_user_actions(&mut self) {
        self.selection.clear_user_actions();
    }

    pub fn ext_counts(&self) -> &HashMap<String, usize> {
        &self.ext_counts
    }

    pub fn errors(&self) -> &[TraverseError] {
        &self.errors
    }

    /// (Re)traverses the codebase with the current config and applies the
    /// configured sort order to the arena.
    pub fn load_codebase(&mut self) -> Result<()> {
        let (arena, ext_counts, errors) = process_codebase(&self.config, self.cache)?;
        self.arena = Some(arena);
        self.ext_counts = ext_counts;
        self.errors = errors;
        self.apply_sort();
        Ok(())
    }

    /// Replaces the configuration and reloads. Selection actions persist
    /// (see module docs); clear them explicitly if unwanted.
    pub fn reload(&mut self, config: Code2PromptConfig) -> Result<()> {
        self.config = config;
        self.load_codebase()
    }

    fn apply_sort(&mut self) {
        let sort_method = self
            .config
            .sort
            .clone()
            .unwrap_or(FileSortMethod::NameAsc);
        if let Some(arena) = self.arena.as_mut() {
            apply_sort_to_arena(arena, &sort_method);
        }
    }

    /// The effective visibility mask: session selection actions resolved
    /// over an all-visible base.
    pub fn visibility_mask(&self) -> Result<VisibilityMask> {
        let arena = self
            .arena
            .as_ref()
            .ok_or_else(|| anyhow!("load_codebase() must be called before visibility_mask()"))?;
        let base = VisibilityMask::all_visible(arena.len());
        Ok(self.selection.to_mask(arena, &base))
    }

    /// Renders the prompt for the loaded arena under `mask`.
    pub fn render(
        &mut self,
        mask: &VisibilityMask,
        tpl_content: &str,
        tpl_name: &str,
        git_options: GitOptions<'_>,
        vars: &Value,
    ) -> Result<RenderOutcome> {
        let config = &self.config;
        let cache = self.cache;
        let arena = self
            .arena
            .as_mut()
            .ok_or_else(|| anyhow!("load_codebase() must be called before render()"))?;
        let renderer = Renderer::new(config, cache);
        renderer.render(arena, mask, tpl_content, tpl_name, git_options, vars)
    }

    /// Convenience: resolve the session selection mask and render.
    pub fn generate_prompt(
        &mut self,
        tpl_content: &str,
        tpl_name: &str,
        git_options: GitOptions<'_>,
        vars: &Value,
    ) -> Result<RenderOutcome> {
        let mask = self.visibility_mask()?;
        self.render(&mask, tpl_content, tpl_name, git_options, vars)
    }
}

/// Applies sorting to all children in the arena based on the sort method.
/// Directories always sort before files.
fn apply_sort_to_arena(arena: &mut Arena, sort_method: &FileSortMethod) {
    arena.sort_all_children(|a: &Node, b: &Node| {
        match (a.is_dir(), b.is_dir()) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }

        match sort_method {
            FileSortMethod::NameAsc => crate::common::cmp_name_ci(&a.name, &b.name),
            FileSortMethod::NameDesc => crate::common::cmp_name_ci(&b.name, &a.name),
            FileSortMethod::DateAsc => {
                let a_mtime = a.data.as_file().and_then(|f| f.mtime);
                let b_mtime = b.data.as_file().and_then(|f| f.mtime);
                a_mtime.cmp(&b_mtime)
            }
            FileSortMethod::DateDesc => {
                let a_mtime = a.data.as_file().and_then(|f| f.mtime);
                let b_mtime = b.data.as_file().and_then(|f| f.mtime);
                b_mtime.cmp(&a_mtime)
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::builtin_templates::default_template;
    use serde_json::json;
    use std::fs;

    fn test_session(dir: &std::path::Path) -> Code2PromptSession<'static> {
        let config = crate::domain::config::Code2PromptConfigBuilder::default()
            .path(dir.to_path_buf())
            .build()
            .expect("config builds");
        Code2PromptSession::new(config, None)
    }

    #[test]
    fn load_and_generate_prompt_respects_selection() {
        let tmp = tempfile::TempDir::new().unwrap();
        fs::write(tmp.path().join("a.rs"), "fn alpha() {}\n").unwrap();
        fs::write(tmp.path().join("b.rs"), "fn beta() {}\n").unwrap();

        let mut session = test_session(tmp.path());
        session.deselect_file("a.rs");
        session.load_codebase().unwrap();
        assert_eq!(session.arena().unwrap().file_count(), 2);

        let outcome = session
            .generate_prompt(
                default_template(),
                "default",
                GitOptions {
                    diff: false,
                    diff_branch: None,
                    log_branch: None,
                },
                &json!({}),
            )
            .unwrap();
        assert!(outcome.prompt.contains("beta"), "prompt:\n{}", outcome.prompt);
        assert!(!outcome.prompt.contains("alpha"), "deselected file leaked:\n{}", outcome.prompt);
    }

    #[test]
    fn render_before_load_is_an_error() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut session = test_session(tmp.path());
        let vars = json!({});
        let err = session
            .generate_prompt(
                default_template(),
                "default",
                GitOptions {
                    diff: false,
                    diff_branch: None,
                    log_branch: None,
                },
                &vars,
            )
            .err()
            .expect("generate_prompt before load_codebase must error");
        assert!(err.to_string().contains("load_codebase"), "{err}");
    }

    #[test]
    fn selection_persists_across_reload() {
        let tmp = tempfile::TempDir::new().unwrap();
        fs::write(tmp.path().join("a.rs"), "fn alpha() {}\n").unwrap();

        let mut session = test_session(tmp.path());
        session.deselect_file("a.rs");
        session.load_codebase().unwrap();
        let config2 = session.config().clone();
        session.reload(config2).unwrap();
        assert!(session.selection.has_user_actions());
        let mask = session.visibility_mask().unwrap();
        let arena = session.arena().unwrap();
        let mut any_visible_file = false;
        for idx in 1..arena.len() {
            if !arena.get(idx).unwrap().is_dir() && mask.is_visible(idx) {
                any_visible_file = true;
            }
        }
        assert!(!any_visible_file, "deselected a.rs became visible after reload");
    }
}
