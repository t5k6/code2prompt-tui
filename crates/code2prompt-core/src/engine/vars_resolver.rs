use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::common::HashMap;
use crate::domain::model::TemplateVariables;
use crate::engine::template::extract_placeholders;

pub struct ResolvedVariables {
    pub resolved: HashMap<String, String>,
    pub missing: Vec<String>,
}

pub fn resolve_and_find_missing(
    template_str: &str,
    cache: Option<&TemplateVariables>,
    config_defaults: Option<&HashMap<String, String>>,
    env_prefix: Option<&str>,
    vars_file: Option<&PathBuf>,
    cli_vars: &[(String, String)],
    no_cache: bool,
) -> Result<ResolvedVariables> {
    // Pre-allocate for typical template variable count (16 variables)
    let mut resolved = HashMap::with_capacity_and_hasher(16, Default::default());

    // 1. Config defaults (Lowest priority)
    if let Some(defaults) = config_defaults {
        resolved.extend(defaults.clone());
    }

    // 2. Cache
    if !no_cache && let Some(c) = cache {
        resolved.extend(c.0.clone());
    }

    // 3. Vars File
    if let Some(path) = vars_file {
        resolved.extend(load_vars_from_file(path)?);
    }

    // 4. Env Vars
    if let Some(prefix) = env_prefix {
        for (k, v) in std::env::vars() {
            if let Some(stripped) = k.strip_prefix(prefix) {
                resolved.insert(stripped.to_lowercase(), v);
            }
        }
    }

    // 5. CLI Args (Highest priority)
    for (k, v) in cli_vars {
        resolved.insert(k.clone(), v.clone());
    }

    // Identify Missing
    let placeholders = extract_placeholders(template_str)
        .map_err(|e| anyhow!("Failed to parse template: {}", e))?;

    let missing: Vec<String> = placeholders
        .into_iter()
        .filter(|p| !resolved.contains_key(p))
        .collect();

    Ok(ResolvedVariables { resolved, missing })
}

fn load_vars_from_file(path: &Path) -> Result<HashMap<String, String>> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read vars file: {}", path.display()))?;

    let map: HashMap<String, String> = match extension.as_str() {
        "toml" => toml::from_str(&content)
            .with_context(|| format!("Failed to parse '{}' as TOML", path.display()))?,
        "json" => serde_json::from_str(&content)
            .with_context(|| format!("Failed to parse '{}' as JSON", path.display()))?,
        _ => {
            anyhow::bail!(
                "Unsupported file type for --vars-file: '{}'. Please use .toml or .json",
                path.display()
            );
        }
    };
    Ok(map)
}
