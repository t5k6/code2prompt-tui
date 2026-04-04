//! Built-in Handlebars templates, embedded into the binary.
//!
//! Every template shipped in `templates/` (plus the default template) is
//! compiled in with `include_str!`, so named builtin templates work from an
//! installed binary anywhere — no source tree or working-directory relative
//! paths required. Explicit `--template <path>` file resolution (see
//! `code2prompt::ui::template::resolve_template`) still takes precedence when the
//! given path exists on disk.

/// (name, content) for every builtin template. Names are the file stems
/// without the `.hbs` suffix; the default template is registered as
/// `"default"`.
const BUILTIN_TEMPLATES: &[(&str, &str)] = &[
    ("default", include_str!("../../default_template.hbs")),
    (
        "binary-exploitation-ctf-solver",
        include_str!("../../templates/binary-exploitation-ctf-solver.hbs"),
    ),
    (
        "claude-xml",
        include_str!("../../templates/claude-xml.hbs"),
    ),
    (
        "clean-up-code",
        include_str!("../../templates/clean-up-code.hbs"),
    ),
    (
        "cryptography-ctf-solver",
        include_str!("../../templates/cryptography-ctf-solver.hbs"),
    ),
    (
        "document-the-code",
        include_str!("../../templates/document-the-code.hbs"),
    ),
    (
        "find-security-vulnerabilities",
        include_str!("../../templates/find-security-vulnerabilities.hbs"),
    ),
    ("fix-bugs", include_str!("../../templates/fix-bugs.hbs")),
    (
        "improve-performance",
        include_str!("../../templates/improve-performance.hbs"),
    ),
    ("refactor", include_str!("../../templates/refactor.hbs")),
    (
        "reverse-engineering-ctf-solver",
        include_str!("../../templates/reverse-engineering-ctf-solver.hbs"),
    ),
    (
        "web-ctf-solver",
        include_str!("../../templates/web-ctf-solver.hbs"),
    ),
    (
        "write-git-commit",
        include_str!("../../templates/write-git-commit.hbs"),
    ),
    (
        "write-github-pull-request",
        include_str!("../../templates/write-github-pull-request.hbs"),
    ),
    (
        "write-github-readme",
        include_str!("../../templates/write-github-readme.hbs"),
    ),
];

/// The embedded default template, used when no other template resolves.
pub fn default_template() -> &'static str {
    // Registered first in BUILTIN_TEMPLATES; the fallback is unreachable in
    // practice but keeps this function total without a panic path.
    BUILTIN_TEMPLATES
        .first()
        .map(|(_, content)| *content)
        .unwrap_or("")
}

/// Looks up a builtin template by name.
///
/// Accepts the bare stem (`"refactor"`), the file name (`"refactor.hbs"`),
/// or a path whose file stem matches (`"templates/refactor.hbs"`), so CLI
/// users can pass `--template refactor` or `--template templates/refactor.hbs`
/// interchangeably. Returns `None` for unknown names.
pub fn builtin_template(name: &str) -> Option<&'static str> {
    let stem = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .strip_suffix(".hbs")
        .unwrap_or_else(|| name.rsplit(['/', '\\']).next().unwrap_or(name));
    BUILTIN_TEMPLATES
        .iter()
        .find(|(n, _)| *n == stem)
        .map(|(_, content)| *content)
}

/// Names of all builtin templates (including `"default"`), in registry order.
pub fn builtin_template_names() -> Vec<&'static str> {
    BUILTIN_TEMPLATES.iter().map(|(n, _)| *n).collect()
}

#[cfg(test)]
mod tests {
    use super::{builtin_template, builtin_template_names, default_template};

    #[test]
    fn registry_covers_default_and_named_templates() {
        let names = builtin_template_names();
        assert!(names.contains(&"default"));
        assert!(names.contains(&"refactor"));
        assert!(names.contains(&"claude-xml"));
        // default + 14 shipped templates
        assert_eq!(names.len(), 15);
    }

    #[test]
    fn lookup_accepts_stem_suffix_and_path_forms() {
        let by_stem = builtin_template("refactor");
        assert!(by_stem.is_some());
        assert_eq!(by_stem, builtin_template("refactor.hbs"));
        assert_eq!(by_stem, builtin_template("templates/refactor.hbs"));
        assert_eq!(by_stem, builtin_template("templates\\refactor.hbs"));
    }

    #[test]
    fn unknown_names_return_none() {
        assert!(builtin_template("no-such-template").is_none());
        assert!(builtin_template("").is_none());
    }

    #[test]
    fn every_builtin_is_non_empty() {
        for name in builtin_template_names() {
            let content = builtin_template(name).expect("listed name must resolve");
            assert!(!content.trim().is_empty(), "{name} template is empty");
        }
    }

    #[test]
    fn default_template_matches_registry() {
        assert_eq!(default_template(), builtin_template("default").unwrap());
    }
}
