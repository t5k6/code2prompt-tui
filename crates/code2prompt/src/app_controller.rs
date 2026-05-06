use anyhow::{Context, Result};
use serde_json::Value;

use code2prompt_core::common::{
    CACHE_KEY_LAST_SELECTION, CACHE_KEY_TEMPLATE_VARS, CACHE_VERSION_KEY,
};
use code2prompt_core::domain::{
    config::{
        Code2PromptConfig, Code2PromptConfigBuilder, ConfigError, ConfigOverride,
        patterns_from_strings,
    },
    file_processor::FileProcessorsConfig,
    model::{LastSelection, TemplateVariables},
};
use code2prompt_core::engine::{
    cache::{CacheManager, hash_config},
    config_file,
    renderer::GitOptions,
    session::Code2PromptSession,
    vars_resolver::{ResolvedVariables, resolve_and_find_missing},
};

use crate::{
    APP_NAME,
    ui::{cli::Cli, output, template},
};


/// Primary orchestration function.
pub fn run(args: Cli) -> Result<()> {
    // 1. Template Resolution
    let (tpl_content, tpl_hash) = template::resolve_template(&args.path, &args.output.template)?;
    if args.output.list_templates {
        print_templates(&args, &tpl_hash);
        return Ok(());
    }

    // 2. Config & Cache Setup
    let cfg_file: config_file::ConfigFile =
        confy::load(APP_NAME, None).context("Failed to load config")?;

    // 3. Initial config (needed before the cache so `--cache` can be honoured)
    let needs_tui = needs_interactive_tui(&args);
    let mut config = build_final_config(&args, &cfg_file, None, needs_tui)?;

    // The JSON cache is always available; the SQLite scan cache only when enabled.
    let cache_manager = CacheManager::new_with_scan_cache(&args.path, config.cache)?;

    // 4. Variable Resolution
    let user_vars_data = resolve_variables(&args, &cfg_file, &cache_manager, &tpl_content)?;

    // 5. Initial Processing (Build Arena)

    // Invalidate cache if config changed
    #[cfg(feature = "cache")]
    {
        let current_ver = format!("{}-{}", tpl_hash, hash_config(&config));
        if let Ok(Some(cached_ver)) = cache_manager.load_json::<String>(CACHE_VERSION_KEY)
            && cached_ver != current_ver
        {
            cache_manager.clear_all_caches()?;
        }
        cache_manager.save_json(CACHE_VERSION_KEY, &current_ver)?;
    }

    let cache_handle = cache_manager.async_sqlite();

    // The session owns the config clone, selection actions and arena from
    // here on; load_codebase also applies the configured sort order.
    let mut session = Code2PromptSession::new(config.clone(), cache_handle);
    for p in &args.filtering.select {
        session.select_file(p);
    }
    for p in &args.filtering.deselect {
        session.deselect_file(p);
    }
    session.load_codebase()?;
    let mut ext_counts = session.ext_counts().clone();

    if !session.errors().is_empty() {
        #[cfg(feature = "logging")]
        tracing::warn!("Encountered {} errors during traversal", session.errors().len());
    }

    // 6. Render
    let git_ops = GitOptions {
        diff: args.git.diff,
        diff_branch: parse_branch_pair(&args.git.git_diff_branch),
        log_branch: parse_branch_pair(&args.git.git_log_branch),
    };

    // Visibility mask: the TUI's pre-computed mask when present, otherwise
    // the session's selection actions resolved over an all-visible base.
    let visibility_mask = session.visibility_mask()?;

    let outcome = session.render(
        &visibility_mask,
        &tpl_content,
        if tpl_hash == "builtin" {
            "default"
        } else {
            "custom"
        },
        git_ops,
        &user_vars_data,
    )?;

    // 7. Output
    let view = code2prompt_core::engine::visible_arena::VisibleArena::new(
        session.arena().expect("arena loaded above"),
        &visibility_mask,
    );
    let visible_files = view.visible_file_count();

    let handler = output::OutputHandler::new(
        &outcome.prompt,
        outcome.token_count,
        view,
        &args,
        session.config(),
    );
    handler.handle()?;

    // In --stdout mode stdout must carry the prompt only (for piping); keep the
    // human-readable summary on stderr.
    let display_path = std::fs::canonicalize(&session.config().path)
        .unwrap_or_else(|_| session.config().path.clone());
    if args.output.stdout {
        let _ = output::print_summary_to(
            &mut std::io::stderr(),
            &display_path.to_string_lossy(),
            visible_files,
        );
    } else {
        output::print_summary(&display_path.to_string_lossy(), visible_files);
    }

    Ok(())
}

fn needs_interactive_tui(args: &Cli) -> bool {
    let _ = args;
    false // TUI lands in a later slice; batch mode only for now.
}

fn print_templates(args: &Cli, _tpl_hash: &str) {
    println!("Template Search Order:");
    println!("1. --template <path> (existing file, or a builtin name below)");
    println!(
        "2. Project-local: {}",
        args.path.join(".code2prompt-tui/template.hbs").display()
    );
    println!("3. User config: <config-dir>/code2prompt-tui/template.hbs");
    println!("4. Built-in default template");
    println!();
    println!("Builtin templates (pass by name, with or without .hbs):");
    for name in code2prompt_core::engine::builtin_templates::builtin_template_names() {
        println!("  {name}");
    }
}

fn resolve_variables(
    args: &Cli,
    cfg: &config_file::ConfigFile,
    cache: &CacheManager,
    tpl_content: &str,
) -> Result<Value> {
    let cached_vars = cache.load_json::<TemplateVariables>(CACHE_KEY_TEMPLATE_VARS)?;
    let ResolvedVariables {
        mut resolved,
        missing,
    } = resolve_and_find_missing(
        tpl_content,
        cached_vars.as_ref(),
        cfg.template.defaults.as_ref(),
        Some("C2P_"),
        args.output.vars_file.as_ref(),
        &args.output.vars,
        args.output.no_var_cache,
    )?;

    #[cfg(feature = "interactive")]
    if !missing.is_empty() && !args.display.no_interactive {
        println!(
            "{}",
            crate::ui::output::colorize_yellow("[i] Your template requires some variables.")
        );
        let new_vars = template::prompt_for_variables(&missing, &resolved)?;
        resolved.extend(new_vars);
        if !args.output.no_var_cache {
            cache.save_json(
                CACHE_KEY_TEMPLATE_VARS,
                &TemplateVariables(resolved.clone()),
            )?;
        }
    }

    serde_json::to_value(&resolved).context("Failed to serialize vars")
}

/// 3. Cli Implementation
///
///    Highest priority CLI arguments
impl ConfigOverride for Cli {
    fn apply_to(&self, b: &mut Code2PromptConfigBuilder) {
        // Boolean flags in Clap are usually false by default, so we only override if true
        // (or if you want CLI flags to disable config settings, you might need Option<bool> in Cli)

        // Logic adaptation: If the user passed the flag, it flips the setting.
        // Current implementation assumes CLI presence = true override.
        if self.display.line_numbers {
            b.line_numbers(true);
        }
        if self.display.hidden {
            b.hidden(true);
        }
        if self.display.follow_symlinks {
            b.follow_symlinks(true);
        }
        if self.display.no_codeblock {
            b.no_codeblock(true);
        }
        if self.display.no_source_tree {
            b.include_source_tree(false);
        }
        if let Some(t) = self.display.tokenizer {
            b.tokenizer(t);
        }

        if let Some(max) = self.processing.max_file_size {
            b.max_file_size(max);
        }
        if self.processing.process_ipynb {
            b.file_processors(FileProcessorsConfig {
                ipynb: code2prompt_core::domain::file_processor::IpynbProcessorConfig {
                    enabled: true,
                    ..Default::default()
                },
            });
        }
        b.path(self.path.clone());
        b.absolute_path(self.display.absolute_paths);
        b.full_directory_tree(self.display.full_directory_tree);
        b.include_priority(self.filtering.include_priority);
        b.sort(self.display.sort.clone());
        b.cache(self.processing.cache);
        b.no_ignore(self.display.no_ignore);

        // Handle token_map override
        if self.display.token_map {
            b.token_map_enabled(true);
        }
    }
}

/// Constructs the final, authoritative configuration.
pub fn build_final_config(
    args: &Cli,
    cfg_file: &code2prompt_core::engine::config_file::ConfigFile,
    gui_overrides: Option<&code2prompt_core::engine::config_file::GuiSettings>,
    force_token_map: bool,
) -> Result<Code2PromptConfig, ConfigError> {
    let mut b = Code2PromptConfigBuilder::default();

    // 1. Layer: Config File
    cfg_file.apply_to(&mut b);

    // 2. Layer: GUI Overrides (if TUI rescan)
    if let Some(gui) = gui_overrides {
        gui.apply_to(&mut b);
    }

    // 3. Layer: CLI Args (Highest priority)
    args.apply_to(&mut b);

    // 4. Special Handling
    if force_token_map {
        b.token_map_enabled(true);
    }

    // 5. Pattern Merging (Complex logic stays here)
    let include_patterns = patterns_from_strings(&build_include_patterns(args))?;
    let exclude_patterns = patterns_from_strings(&build_exclude_patterns(args, cfg_file))?;
    b.include_patterns(include_patterns);
    b.exclude_patterns(exclude_patterns);

    b.build()
}

/// Helper to compose the list of include patterns.
fn build_include_patterns(args: &Cli) -> Vec<String> {
    let mut patterns = args.filtering.include.clone();
    patterns.extend(
        args.filtering
            .extensions
            .iter()
            .map(|ext| format!("**/*.{}", ext)),
    );
    patterns
}

/// Helper to compose the list of exclude patterns from defaults, config file, and CLI.
fn build_exclude_patterns(
    args: &Cli,
    cfg_file: &code2prompt_core::engine::config_file::ConfigFile,
) -> Vec<String> {
    const DEFAULT_EXCLUDES: &[&str] = &[
        ".git/",
        ".svn/",
        ".hg/",
        "*.exe",
        "*.dll",
        "target/",
        "node_modules/",
    ];
    let mut patterns = cfg_file.exclude.clone().unwrap_or_default();
    patterns.extend(args.filtering.exclude.clone());

    let no_defaults =
        args.display.no_default_excludes || cfg_file.no_default_excludes.unwrap_or(false);
    if !no_defaults {
        patterns.extend(DEFAULT_EXCLUDES.iter().map(|s| s.to_string()));
    }
    patterns
}

fn parse_branch_pair(branches: &Option<Vec<String>>) -> Option<(&str, &str)> {
    branches.as_ref().and_then(|v| {
        v.first()
            .zip(v.get(1))
            .map(|(a, b)| (a.as_str(), b.as_str()))
    })
}
