use code2prompt_core::domain::filter::FileMatcher;
use globset::Glob;
use quickcheck::TestResult;
use quickcheck_macros::quickcheck;
use std::path::PathBuf;

#[test]
fn test_only_include_filters_correctly() {
    let matcher = FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
        path: PathBuf::from("."),
        include_patterns: vec!["**/*.rs".parse().unwrap()],
        exclude_patterns: vec![],
        ..Default::default()
    })
    .unwrap();

    // Should be included
    assert!(matcher.is_match(&PathBuf::from("src/main.rs")));
    // Should be excluded because it doesn't match the include pattern
    assert!(!matcher.is_match(&PathBuf::from("README.md")));
}

#[test]
fn test_only_exclude_filters_correctly() {
    let matcher = FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
        path: PathBuf::from("."),
        include_patterns: vec![],
        exclude_patterns: vec!["**/*.log".parse().unwrap()],
        ..Default::default()
    })
    .unwrap();

    // Should be included because it doesn't match the exclude pattern
    assert!(matcher.is_match(&PathBuf::from("src/main.rs")));
    // Should be excluded
    assert!(!matcher.is_match(&PathBuf::from("debug.log")));
}

#[quickcheck]
fn prop_no_patterns_includes_all(path: String) -> TestResult {
    if path.contains('\\') {
        return TestResult::discard();
    }
    let matcher = FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
        path: PathBuf::from("."),
        include_patterns: vec![],
        exclude_patterns: vec![],
        ..Default::default()
    })
    .unwrap();

    TestResult::from_bool(matcher.is_match(&PathBuf::from(&path)))
}

#[quickcheck]
fn prop_exclusion_overrides_implicit_inclusion(path: String, pattern: String) -> TestResult {
    if Glob::new(&pattern).is_err() || glob::Pattern::new(&pattern).is_err() || path.contains('\\')
    {
        return TestResult::discard();
    }
    let matcher = FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
        path: PathBuf::from("."),
        include_patterns: vec![],
        exclude_patterns: vec![pattern.parse().unwrap()],
        ..Default::default()
    })
    .unwrap();

    let is_match = matcher.is_match(&PathBuf::from(&path));

    // Check if the path matches the exclude pattern
    let exclude_glob = Glob::new(&pattern).unwrap();
    let is_excluded = exclude_glob.compile_matcher().is_match(&path);

    // If excluded, should not be included; else should be included
    let expected = !is_excluded;
    TestResult::from_bool(is_match == expected)
}

#[quickcheck]
fn prop_include_priority_works_on_conflict(path: String, pattern: String) -> TestResult {
    if Glob::new(&pattern).is_err() || glob::Pattern::new(&pattern).is_err() || path.contains('\\')
    {
        return TestResult::discard();
    }
    let matcher_with_priority =
        FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
            path: PathBuf::from("."),
            include_patterns: vec![pattern.parse().unwrap()],
            exclude_patterns: vec![pattern.parse().unwrap()],
            include_priority: true,
            ..Default::default()
        })
        .unwrap();

    let matcher_without_priority =
        FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
            path: PathBuf::from("."),
            include_patterns: vec![pattern.parse().unwrap()],
            exclude_patterns: vec![pattern.parse().unwrap()],
            include_priority: false,
            ..Default::default()
        })
        .unwrap();

    if !matcher_with_priority.is_match(&PathBuf::from(&path)) {
        return TestResult::discard();
    }

    let with_priority = matcher_with_priority.is_match(&PathBuf::from(&path));
    let without_priority = matcher_without_priority.is_match(&PathBuf::from(&path));

    TestResult::from_bool(with_priority && !without_priority)
}

#[test]
fn test_include_priority_does_not_affect_implicit_inclusion() {
    // Bug #3: include_priority should only apply to EXPLICIT includes
    // When include_patterns is empty, all files are implicitly included
    // Setting include_priority=true should NOT override exclusions in this case
    let matcher = FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
        path: PathBuf::from("."),
        include_patterns: vec![], // Empty - implicit inclusion
        exclude_patterns: vec!["target/**".parse().unwrap()],
        include_priority: true, // Should not affect implicit inclusions
        ..Default::default()
    })
    .unwrap();

    // Normal file should be included
    assert!(
        matcher.is_match(&PathBuf::from("src/main.rs")),
        "Normal file should be included"
    );

    // Excluded file should be excluded, even with include_priority=true
    assert!(
        !matcher.is_match(&PathBuf::from("target/debug.txt")),
        "Excluded file should be excluded (include_priority should not apply to implicit inclusion)"
    );
}

#[test]
fn test_include_priority_applies_to_explicit_conflicts() {
    // Verify that include_priority DOES work for explicit conflicts
    let matcher_with_priority =
        FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
            path: PathBuf::from("."),
            include_patterns: vec!["**/*.rs".parse().unwrap()],
            exclude_patterns: vec!["target/**".parse().unwrap()],
            include_priority: true,
            ..Default::default()
        })
        .unwrap();

    let matcher_without_priority =
        FileMatcher::new(&code2prompt_core::domain::config::Code2PromptConfig {
            path: PathBuf::from("."),
            include_patterns: vec!["**/*.rs".parse().unwrap()],
            exclude_patterns: vec!["target/**".parse().unwrap()],
            include_priority: false,
            ..Default::default()
        })
        .unwrap();

    // File matches both include and exclude patterns
    let conflicted_file = PathBuf::from("target/main.rs");

    // With priority: should be included
    assert!(
        matcher_with_priority.is_match(&conflicted_file),
        "With include_priority=true, explicitly included files should override exclusions"
    );

    // Without priority: should be excluded
    assert!(
        !matcher_without_priority.is_match(&conflicted_file),
        "With include_priority=false, exclusions should win"
    );
}
