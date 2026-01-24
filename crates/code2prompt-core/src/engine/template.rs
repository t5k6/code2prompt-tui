//! Template engine logic for rendering Handlebars templates.
//!
//! This module contains the core template engine functionality, including:
//! - Template placeholder extraction
//! - Handlebars setup and configuration
//! - Template rendering
//! - Output format handling

use std::collections::HashSet;

use anyhow::{Context, Result};

use crate::domain::config::OutputFormat;

#[cfg(feature = "templating")]
use handlebars::{
    Handlebars, no_escape,
    template::{Parameter, TemplateElement},
};

/// Returns the set of built-in template identifiers that should not be treated as custom variables.
fn get_built_in_identifiers() -> HashSet<&'static str> {
    [
        "absolute_code_path",
        "files",
        "source_tree",
        "git_diff",
        "git_diff_branch",
        "git_log_branch",
        "path",
        "extension",
        "code",
        "token_count",
        "vars",
    ]
    .iter()
    .copied()
    .collect()
}

#[cfg(feature = "templating")]
/// Extracts placeholder names from a template by traversing its AST.
///
/// This function parses the template and identifies custom variables that need
/// to be resolved, excluding built-in identifiers.
pub fn extract_placeholders(template_str: &str) -> Result<Vec<String>> {
    let mut handlebars = Handlebars::new();
    handlebars
        .register_template_string("template_for_inspection", template_str)
        .context("Failed to parse template for variable inspection")?;

    let template = handlebars
        .get_template("template_for_inspection")
        .expect("Template was just registered");

    let mut raw_paths = HashSet::new();
    find_vars_in_elements(&template.elements, &mut raw_paths);

    let built_in_identifiers = get_built_in_identifiers();
    let mut custom_vars = HashSet::new();

    for path in raw_paths {
        if let Some(custom) = path.strip_prefix("vars.") {
            // Handles `vars.custom_var` -> "custom_var"
            let var_name = custom.split('.').next().unwrap_or(custom);
            custom_vars.insert(var_name.to_string());
        } else if !path.contains('.') && !built_in_identifiers.contains(path.as_str()) {
            // Handles `{{goal}}`
            custom_vars.insert(path);
        }
    }

    Ok(custom_vars.into_iter().collect())
}

#[cfg(not(feature = "templating"))]
pub fn extract_placeholders(_template_str: &str) -> Result<Vec<String>> {
    Ok(Vec::new())
}

#[cfg(feature = "templating")]
/// Helper to extract the string representation of a template parameter.
fn process_param(param: &Parameter, paths: &mut HashSet<String>) {
    match param {
        // `Name` is used for simple variables like `{{foo}}`
        Parameter::Name(name) => {
            paths.insert(name.clone());
        }
        // `Path` is used for dotted paths like `{{vars.bar}}`
        Parameter::Path(path) => {
            // Extract the raw string from Path enum variants
            let path_str = match path {
                handlebars::Path::Relative((_, raw)) => raw.clone(),
                handlebars::Path::Local((_, _, raw)) => raw.clone(),
            };
            paths.insert(path_str);
        }
        // Ignore other variants like literals, etc.
        _ => {}
    }
}

#[cfg(feature = "templating")]
/// Recursive helper to find variable paths within a slice of TemplateElements.
fn find_vars_in_elements(elements: &[TemplateElement], paths: &mut HashSet<String>) {
    for element in elements {
        match element {
            // A simple statement like `{{foo}}` or `{{vars.bar}}`
            TemplateElement::Expression(expr) => {
                // The expression's name is a Parameter
                process_param(&expr.name, paths);
            }
            // A block like `{{#if foo}}...{{/if}}`
            TemplateElement::HelperBlock(block) => {
                // The block's parameters are a Vec<Parameter>
                for param in &block.params {
                    process_param(param, paths);
                }
                // Recurse into sub-templates
                if let Some(tpl) = &block.template {
                    find_vars_in_elements(&tpl.elements, paths);
                }
                if let Some(tpl) = &block.inverse {
                    find_vars_in_elements(&tpl.elements, paths);
                }
            }
            _ => {}
        }
    }
}

#[cfg(feature = "templating")]
/// Set up the Handlebars template engine with appropriate escaping based on output format.
pub fn handlebars_setup<'a>(
    template_str: &str,
    template_name: &str,
    output_format: OutputFormat,
) -> Result<Handlebars<'a>> {
    let mut handlebars = Handlebars::new();

    // Code prompts must never be HTML-escaped: `{{code}}` substitutions carry
    // raw source text (angle brackets included). Output-format envelopes
    // (markdown/json/xml) are applied by the output layer, not by escaping
    // template substitutions, so rendering is always `no_escape`.
    let _ = output_format;
    handlebars.register_escape_fn(no_escape);

    handlebars
        .register_template_string(template_name, template_str)
        .map_err(|e| anyhow::anyhow!("Failed to register template: {}", e))?;

    Ok(handlebars)
}

#[cfg(feature = "templating")]
/// Renders the template with the provided data.
pub fn render_template(
    handlebars: &Handlebars,
    template_name: &str,
    data: &serde_json::Value,
) -> Result<String> {
    let rendered = handlebars
        .render(template_name, data)
        .map_err(|e| anyhow::anyhow!("Failed to render template: {}", e))?;
    Ok(rendered.trim().to_string())
}
