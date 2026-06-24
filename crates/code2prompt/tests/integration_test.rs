use assert_cmd::Command;
use predicates::prelude::*;
use predicates::str::contains;
use rusqlite::Connection;
use std::fs::{self, File, read_to_string};
use std::io::Write;
use std::path::Path;
use tempfile::tempdir; // Use the struct directly

fn create_temp_file(dir: &Path, name: &str, content: &str) {
    let file_path = dir.join(name);
    let parent_dir = file_path.parent().unwrap();
    fs::create_dir_all(parent_dir).unwrap();
    let mut file = File::create(&file_path).unwrap();
    writeln!(file, "{}", content).unwrap();
}

fn create_test_hierarchy(base_path: &Path) {
    let lowercase_dir = base_path.join("lowercase");
    let uppercase_dir = base_path.join("uppercase");

    fs::create_dir_all(&lowercase_dir).unwrap();
    fs::create_dir_all(&uppercase_dir).unwrap();

    let files = vec![
        ("lowercase/foo.py", "content foo.py"),
        ("lowercase/bar.py", "content bar.py"),
        ("lowercase/baz.py", "content baz.py"),
        ("lowercase/qux.txt", "content qux.txt"),
        ("lowercase/corge.txt", "content corge.txt"),
        ("lowercase/grault.txt", "content grault.txt"),
        ("uppercase/FOO.py", "CONTENT FOO.PY"),
        ("uppercase/BAR.py", "CONTENT BAR.PY"),
        ("uppercase/BAZ.py", "CONTENT BAZ.PY"),
        ("uppercase/QUX.txt", "CONTENT QUX.TXT"),
        ("uppercase/CORGE.txt", "CONTENT CORGE.TXT"),
        ("uppercase/GRAULT.txt", "CONTENT GRAULT.TXT"),
    ];

    for (file_path, content) in files {
        create_temp_file(base_path, file_path, content);
    }
}

fn read_output_file(dir: &Path, file_name: &str) -> String {
    let file_path = dir.join(file_name);
    read_to_string(&file_path)
        .unwrap_or_else(|_| panic!("Failed to read output file: {:?}", file_path))
}

mod tests {
    use super::*;
    use std::io::Read;
    use tempfile::TempDir;

    struct TestEnv {
        dir: TempDir,
        output_file: String,
    }

    impl TestEnv {
        fn new() -> Self {
            let dir = tempdir().unwrap();
            create_test_hierarchy(dir.path());
            let output_file = dir.path().join("output.txt").to_str().unwrap().to_string();
            TestEnv { dir, output_file }
        }

        fn command(&self) -> Command {
            let mut cmd = Command::cargo_bin("code2prompt-tui")
                .expect("Failed to find code2prompt-tui binary");
            cmd.arg(self.dir.path().to_str().unwrap())
                .arg("--no-interactive")
                .arg("--output-file")
                .arg(&self.output_file)
                .arg("--no-clipboard")
                // Set the environment variable for the child process
                .env("C2P_CACHE_DIR", self.dir.path());
            cmd
        }

        fn read_output(&self) -> String {
            read_output_file(self.dir.path(), "output.txt")
        }
    }

    #[test]
    fn test_include_extensions() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--include=**/*.py").assert().success();

        let output = env.read_output();
        assert!(contains("foo.py").eval(&output));
        assert!(contains("content foo.py").eval(&output));
        assert!(contains("FOO.py").eval(&output));
        assert!(contains("CONTENT FOO.PY").eval(&output));
        assert!(contains("content qux.txt").not().eval(&output));
    }

    #[test]
    fn test_include_files() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--include=**/foo.py,**/bar.py").assert().success();

        let output = env.read_output();
        assert!(contains("foo.py").eval(&output));
        assert!(contains("content foo.py").eval(&output));
        assert!(contains("bar.py").eval(&output));
        assert!(contains("content bar.py").eval(&output));
        assert!(contains("lowercase/baz.py").not().eval(&output));
        assert!(contains("content baz.py").not().eval(&output));
    }

    #[test]
    fn test_include_folders() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--include=**/lowercase/**").assert().success();

        let output = env.read_output();
        assert!(contains("foo.py").eval(&output));
        assert!(contains("content foo.py").eval(&output));
        assert!(contains("baz.py").eval(&output));
        assert!(contains("content baz.py").eval(&output));
        assert!(contains("uppercase/FOO").not().eval(&output));
    }

    #[test]
    fn test_exclude_files() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--exclude=**/foo.py,**/bar.py").assert().success();

        let output = env.read_output();
        assert!(contains("baz.py").eval(&output));
        assert!(contains("content baz.py").eval(&output));
        assert!(contains("lowercase/foo.py").not().eval(&output));
        assert!(contains("content foo.py").not().eval(&output));
        assert!(contains("lowercase/bar.py").not().eval(&output)); // `bar.py` isn't created in the test hierarchy
        assert!(contains("content bar.py").not().eval(&output));
    }

    #[test]
    fn test_exclude_folders() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--exclude=**/uppercase/**").assert().success();

        let output = env.read_output();
        assert!(contains("foo.py").eval(&output));
        assert!(contains("content foo.py").eval(&output));
        assert!(contains("baz.py").eval(&output));
        assert!(contains("content baz.py").eval(&output));
        assert!(contains("CONTENT FOO.py").not().eval(&output));
    }

    #[test]
    fn test_include_exclude_with_include_priority() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--include=**/*.py")
            // Exclude an entire directory
            .arg("--exclude=**/uppercase/**")
            .arg("--include-priority")
            .assert()
            .success();

        let output = env.read_output();

        // Files in `lowercase` should be included because they match `**/*.py` and are not excluded.
        assert!(contains("lowercase/foo.py").eval(&output));
        assert!(contains("lowercase/bar.py").eval(&output));
        assert!(contains("lowercase/baz.py").eval(&output));

        // Files in `uppercase` are matched by BOTH include and exclude patterns.
        // Because `--include-priority` is on, they SHOULD be included.
        assert!(contains("uppercase/FOO.py").eval(&output));
        assert!(contains("uppercase/BAR.py").eval(&output));
        assert!(contains("uppercase/BAZ.py").eval(&output));

        // Text files should not be included as they don't match `**/*.py`
        assert!(contains("qux.txt").not().eval(&output));
    }

    #[test]
    fn test_include_exclude_with_exclude_priority() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--include=**/*.py,**/lowercase/**")
            .arg("--exclude=**/foo.py,**/uppercase/**")
            .assert()
            .success();

        let output = env.read_output();
        assert!(contains("lowercase/baz.py").eval(&output));
        assert!(contains("content baz.py").eval(&output));
        assert!(contains("lowercase/foo.py").not().eval(&output));
        assert!(contains("uppercase/FOO.py").not().eval(&output));
    }

    #[test]
    fn test_no_filters() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.assert().success();

        let output = env.read_output();
        assert!(contains("foo.py").eval(&output));
        assert!(contains("content foo.py").eval(&output));
        assert!(contains("baz.py").eval(&output));
        assert!(contains("content baz.py").eval(&output));
        assert!(contains("FOO.py").eval(&output));
        assert!(contains("CONTENT FOO.PY").eval(&output));
        assert!(contains("BAZ.py").eval(&output));
        assert!(contains("CONTENT BAZ.PY").eval(&output));
    }

    #[test]
    fn test_exclude_extensions() {
        let dir = TempDir::new().unwrap();
        create_test_hierarchy(dir.path());
        let output_file = dir.path().join("output.txt");

        let mut cmd = Command::cargo_bin("code2prompt-tui").unwrap();
        cmd.arg(dir.path())
            .arg("--no-interactive")
            .arg("--output-file")
            .arg(&output_file)
            .arg("--no-clipboard")
            .env("C2P_CACHE_DIR", dir.path())
            .arg("--exclude=**/*.txt") // Use glob patterns for better precision
            .assert()
            .success();

        let output = fs::read_to_string(&output_file).unwrap();
        assert!(contains("foo.py").eval(&output));
        assert!(!contains("qux.txt").eval(&output));
    }

    #[test]
    fn test_cache_functionality() {
        let env = TestEnv::new();

        // Compute the expected cache database path using the same logic as the application
        let cache_path = {
            use code2prompt_core::engine::utils::RepoCachePath;
            // Set the env var for this calculation to match the child process
            unsafe {
                std::env::set_var("C2P_CACHE_DIR", env.dir.path());
            }
            RepoCachePath::new(env.dir.path())
                .unwrap()
                .get_cache_file_path("scan_cache", "sqlite")
                .unwrap()
        };

        // Run with caching enabled
        let mut cmd = env.command();
        cmd.arg("--cache") // Enable caching
            .arg("--no-default-excludes") // Ensure all files are processed
            .assert()
            .success();

        // Keep the TempDir alive while we query the cache
        // A small sleep to allow the async writer to flush, but no longer need to wait for other processes
        std::thread::sleep(std::time::Duration::from_millis(100));

        // Verify the cache database was created and populated
        assert!(
            cache_path.exists(),
            "Cache database should be created at {}",
            cache_path.display()
        );

        // Query the database to verify cache entries were written
        let conn = Connection::open(&cache_path).expect("Failed to open cache database");

        // Check that files were cached
        let mut stmt = conn
            .prepare("SELECT COUNT(*) FROM file_cache")
            .expect("Failed to prepare statement");
        let count: i64 = stmt
            .query_row([], |row| row.get(0))
            .expect("Failed to get count");

        // We expect at least some files to be cached (the Python files from our test hierarchy)
        assert!(
            count > 0,
            "Cache should contain entries, but found {}",
            count
        );

        // Verify specific file content was cached
        let mut stmt = conn
            .prepare("SELECT content FROM file_cache WHERE path = ?")
            .expect("Failed to prepare statement");
        let compressed_content: Option<Vec<u8>> =
            stmt.query_row(["lowercase/foo.py"], |row| row.get(0)).ok();

        let content = if let Some(bytes) = compressed_content {
            let mut decoder = flate2::read::GzDecoder::new(&bytes[..]);
            let mut decompressed = String::new();
            decoder
                .read_to_string(&mut decompressed)
                .expect("Failed to decompress cached content");
            Some(decompressed)
        } else {
            None
        };

        // The cache now stores content even without token_map enabled
        assert!(
            content.is_some(),
            "Content should be cached even without token_map enabled"
        );
        assert_eq!(
            content.unwrap().trim(),
            "content foo.py",
            "Cached content does not match original file content"
        );
    }

    #[test]
    fn test_default_directory_excludes() {
        let env = TestEnv::new();
        create_temp_file(env.dir.path(), "target/artifact.py", "generated artifact");

        let mut cmd = env.command();
        cmd.assert().success();

        let output = env.read_output();
        assert!(
            !output.contains("generated artifact"),
            "Files inside the default-excluded `target/` directory must not be included"
        );
        assert!(!output.contains("target/artifact.py"));
    }

    #[test]
    fn test_xml_output_format() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("-F").arg("xml").assert().success();

        let output = env.read_output();
        assert!(
            output.starts_with("<?xml"),
            "XML output must start with a declaration"
        );
        assert!(output.contains("<token_count>"));
        assert!(output.contains("<model_info>"));
        assert!(output.contains("<prompt><![CDATA["));
        assert!(output.contains("]]></prompt>"));
        assert!(output.contains("</code2prompt>"));
        assert!(output.contains("content foo.py"));
    }

    #[test]
    fn test_stdout_mode_prints_prompt_only() {
        let env = TestEnv::new();
        let mut cmd = Command::cargo_bin("code2prompt-tui").unwrap();
        cmd.arg(env.dir.path())
            .arg("--no-interactive")
            .arg("--stdout")
            .arg("--no-clipboard")
            .env("C2P_CACHE_DIR", env.dir.path())
            .assert()
            .success()
            .stdout(contains("content foo.py"))
            .stdout(contains("Directory Processed").not())
            .stderr(contains("Directory Processed"));
    }

    #[test]
    fn test_scan_cache_disabled_without_flag() {
        let env = TestEnv::new();

        let cache_path = {
            use code2prompt_core::engine::utils::RepoCachePath;
            unsafe {
                std::env::set_var("C2P_CACHE_DIR", env.dir.path());
            }
            RepoCachePath::new(env.dir.path())
                .unwrap()
                .get_cache_file_path("scan_cache", "sqlite")
                .unwrap()
        };

        let mut cmd = env.command();
        cmd.assert().success();

        assert!(
            !cache_path.exists(),
            "The SQLite scan cache must only be created when --cache is passed"
        );
    }

    #[test]
    fn test_no_source_tree_flag() {
        let env = TestEnv::new();
        let mut cmd = env.command();
        cmd.arg("--no-source-tree").assert().success();

        let output = env.read_output();

        // The output should not contain the source tree header when --no-source-tree is used
        assert!(
            !output.contains("📂 Directory Processed:"),
            "Output should not contain source tree when --no-source-tree flag is used"
        );

        // But it should still contain file contents
        assert!(
            output.contains("content foo.py"),
            "Output should still contain file contents when source tree is disabled"
        );
    }
}
