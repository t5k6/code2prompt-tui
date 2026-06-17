use code2prompt::ui::template::{
    OutputFormat, extract_placeholders, handlebars_setup, render_template,
};
use serde_json::json;

#[test]
fn test_handlebars_setup() {
    let template_str = "Hello, {{name}}!";
    let handlebars = handlebars_setup(template_str, "test", OutputFormat::Markdown)
        .expect("Failed to set up Handlebars");
    let data = json!({ "name": "Bernard" });
    let rendered = render_template(&handlebars, "test", &data);
    assert_eq!(rendered.unwrap(), "Hello, Bernard!");
}

#[test]
fn test_extract_placeholders_simple() {
    let template_str = "{{name}} is learning {{language}}!";
    let mut vars = extract_placeholders(template_str).unwrap();
    vars.sort(); // Sort for deterministic comparison
    assert_eq!(vars, vec!["language", "name"]);
}

#[test]
fn test_extract_placeholders_ignores_builtins_and_paths() {
    let template_str = r#"
        Project: {{absolute_code_path}}
        {{#each files}}
            Path: {{this.path}}
        {{/each}}
        User var: {{goal}}
        Diff: {{git_diff}}
    "#;
    let vars = extract_placeholders(template_str).unwrap();
    assert_eq!(vars, vec!["goal"]);
}

#[test]
fn test_extract_placeholders_ignores_vars_namespace() {
    let template_str = "{{vars.custom_var}} is a user variable, but {{vars}} should be ignored.";
    let vars = extract_placeholders(template_str).unwrap();
    // Should extract "custom_var" but ignore "vars" as built-in
    assert_eq!(vars, vec!["custom_var"]);
}
