use crate::common::code;
use crate::core::arena::{Arena, NodeData};
#[cfg(feature = "git")]
use crate::domain::git::{get_git_diff, get_git_diff_between_branches, get_git_log};
use crate::domain::{config::Code2PromptConfig, token};
#[cfg(feature = "templating")]
use crate::engine::template::handlebars_setup;
use crate::engine::tree_view::build_tree_view;
use crate::engine::visibility::VisibilityMask;
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use std::borrow::Cow;
use std::sync::Arc;

/// Represents a single file within the template context.
#[derive(Debug, Serialize)]
pub struct FileContext<'a> {
    pub path: Cow<'a, str>,
    pub extension: Cow<'a, str>,
    pub code: Cow<'a, str>,
    pub token_count: Option<usize>,
}

/// The complete, serializable context passed to the template engine.
#[derive(Debug, Serialize)]
pub struct TemplateContext<'a> {
    pub absolute_code_path: Cow<'a, str>,
    pub files: Vec<FileContext<'a>>,
    pub source_tree: Cow<'a, str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_diff: Option<Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_diff_branch: Option<Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_log_branch: Option<Cow<'a, str>>,
}

/// Zero-allocation wrapper to merge vars into the context during serialization.
#[derive(Serialize)]
struct FullContext<'a> {
    #[serde(flatten)]
    base: TemplateContext<'a>,
    vars: &'a Value,
}

pub struct RenderOutcome {
    pub prompt: String,
    pub token_count: usize,
}

pub struct Renderer<'a> {
    config: &'a Code2PromptConfig,
    cache: Option<&'a crate::engine::cache::sqlite::AsyncSqliteCacheHandle>,
}

impl<'a> Renderer<'a> {
    pub fn new(
        config: &'a Code2PromptConfig,
        cache: Option<&'a crate::engine::cache::sqlite::AsyncSqliteCacheHandle>,
    ) -> Self {
        Self { config, cache }
    }

    /// Prepares the data, populates code (JIT), and renders the template.
    pub fn render(
        &self,
        arena: &mut Arena,
        visibility: &VisibilityMask,
        template_content: &str,
        template_name: &str,
        git_options: GitOptions,
        user_vars: &Value,
    ) -> Result<RenderOutcome> {
        // The arena is sorted by the session before rendering; sorting
        // again here would be a duplicate O(N log N) pass.

        // 1. Load Code JIT (Memory optimization: only load visible files)
        #[cfg(feature = "cache")]
        self.populate_code_jit(arena, visibility)?;

        // 2. Build Context
        let context = self.build_context(arena, visibility, git_options)?;

        // 3. Render
        self.render_template(context, user_vars, template_content, template_name)
    }

    fn populate_code_jit(&self, arena: &mut Arena, visibility: &VisibilityMask) -> Result<()> {
        let Some(cache) = self.cache else {
            return Ok(());
        };

        // Identify files needing code
        let mut path_buf = String::new();
        let files_to_load: Vec<(usize, String)> = arena
            .iter_files()
            .filter_map(|(idx, node)| {
                // Use visibility mask instead of NodeFlags::HIDDEN
                if !visibility.is_visible(idx) {
                    return None;
                }
                if let NodeData::File(ref data) = node.data {
                    if data.code.is_none() {
                        arena.write_path_to_buf(idx, &mut path_buf);
                        Some((idx, path_buf.clone()))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect();

        if files_to_load.is_empty() {
            return Ok(());
        };

        let paths: Vec<&str> = files_to_load.iter().map(|(_, p)| p.as_str()).collect();
        let cached_contents = cache.get_cached_contents_sync(&paths)?;

        // Apply Cached - Store RAW content only (Arc clone, no copy)
        for (idx, path) in &files_to_load {
            if let Some(content) = cached_contents.get(path) {
                arena.load_code(*idx, Arc::clone(content));
            }
        }

        // Read Uncached from Disk - Store RAW content only
        let uncached: Vec<_> = files_to_load
            .into_iter()
            .filter(|(_, p)| !cached_contents.contains_key(p))
            .collect();
        for (idx, _) in uncached {
            let abs_path = arena.path_to_absolute(idx);
            if let Ok(bytes) = std::fs::read(&abs_path) {
                // Same decoding/processing as traversal (encoding-aware,
                // processor-aware) — never a bare read_to_string here.
                let ext = abs_path.extension().and_then(|e| e.to_str());
                let processor = crate::domain::file_processor::get_processor_for_extension(
                    ext,
                    &self.config.file_processors,
                );
                let content = processor.process(&bytes, &abs_path);
                if !content.is_empty() {
                    arena.load_code(idx, Arc::from(content));
                }
            }
        }
        Ok(())
    }

    fn build_context<'b>(
        &self,
        arena: &'b Arena,
        visibility: &VisibilityMask,
        git: GitOptions,
    ) -> Result<TemplateContext<'b>> {
        let mut path_buf = String::new();
        let files_context: Vec<FileContext<'_>> = arena
            .iter_files()
            .filter_map(|(idx, node)| {
                // Use visibility mask instead of NodeFlags::HIDDEN
                if !visibility.is_visible(idx) {
                    return None;
                }
                let NodeData::File(ref data) = node.data else {
                    return None;
                };
                let raw_code = data.code.as_ref()?;

                let path = if self.config.absolute_path {
                    Cow::Owned(arena.path_to_absolute(idx).to_string_lossy().into_owned())
                } else {
                    arena.write_path_to_buf(idx, &mut path_buf);
                    Cow::Owned(path_buf.clone())
                };

                // Apply wrapping HERE during context building, not during storage
                let extension = data.extension.as_deref().unwrap_or("");
                let wrapped_code = code::wrap(
                    raw_code,
                    extension,
                    self.config.line_numbers,
                    self.config.no_codeblock,
                );

                Some(FileContext {
                    path,
                    extension: Cow::Borrowed(extension),
                    code: Cow::Owned(wrapped_code),
                    token_count: data.token_count,
                })
            })
            .collect();

        let source_tree = if self.config.include_source_tree {
            Cow::Owned(build_tree_view(
                &self.config.path,
                Some(arena),
                Some(visibility),
                self.config.full_directory_tree,
            )?)
        } else {
            Cow::Borrowed("")
        };

        let mut context = TemplateContext {
            absolute_code_path: Cow::Owned(crate::common::format::format_path_label(
                &self.config.path,
                &self.config.path,
            )?),
            files: files_context,
            source_tree,
            git_diff: None,
            git_diff_branch: None,
            git_log_branch: None,
        };

        #[cfg(feature = "git")]
        {
            if git.diff
                && let Ok(Some(d)) = get_git_diff(&self.config.path)
            {
                context.git_diff = Some(Cow::Owned(d));
            }
            if let Some((a, b)) = git.diff_branch
                && let Ok(Some(d)) = get_git_diff_between_branches(&self.config.path, a, b)
            {
                context.git_diff_branch = Some(Cow::Owned(d));
            }
            if let Some((a, b)) = git.log_branch
                && let Ok(Some(l)) = get_git_log(&self.config.path, a, b)
            {
                context.git_log_branch = Some(Cow::Owned(l));
            }
        }

        Ok(context)
    }

    fn render_template(
        &self,
        context: TemplateContext<'_>,
        vars: &Value,
        template_content: &str,
        template_name: &str,
    ) -> Result<RenderOutcome> {
        #[cfg(feature = "templating")]
        {
            // Use the FullContext wrapper to combine data without intermediate allocations
            let full_context = FullContext {
                base: context,
                vars,
            };

            let hbs = handlebars_setup(
                template_content,
                template_name,
                crate::domain::config::OutputFormat::Markdown,
            )?;

            // Render directly from the struct reference
            let mut rendered = hbs
                .render(template_name, &full_context)
                .map_err(|e| anyhow::anyhow!("Template render failed: {}", e))?;

            // Trim in place: `trim().to_string()` would allocate and copy the
            // entire rendered prompt (potentially hundreds of MB) just to drop
            // a few whitespace bytes at the edges.
            let leading = rendered.len() - rendered.trim_start().len();
            rendered.drain(..leading);
            rendered.truncate(rendered.trim_end().len());

            let token_count = token::count_tokens(&rendered, self.config.tokenizer)?;

            Ok(RenderOutcome {
                prompt: rendered,
                token_count,
            })
        }

        #[cfg(not(feature = "templating"))]
        {
            let mut prompt = String::new();
            for file in &context.files {
                prompt.push_str(&format!("--- File: {} ---\n{}\n", file.path, file.code));
            }
            let token_count = token::count_tokens(&prompt, self.config.tokenizer)?;
            Ok(RenderOutcome {
                prompt,
                token_count,
            })
        }
    }
}

pub struct GitOptions<'a> {
    pub diff: bool,
    pub diff_branch: Option<(&'a str, &'a str)>,
    pub log_branch: Option<(&'a str, &'a str)>,
}
