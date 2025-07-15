#[cfg(feature = "git")]
use code2prompt_core::domain::git::{get_git_diff, get_git_diff_between_branches, get_git_log};

#[cfg(feature = "git")]
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::process::Command;
    use tempfile::{TempDir, tempdir};

    // ─────────────────
    // Helper Functions
    // ─────────────────

    /// Run a git command in `repo_dir`, returning stdout as a trimmed string.
    #[allow(dead_code)]
    fn git(repo_dir: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(repo_dir)
            .output()
            .expect("git command should succeed");
        assert!(
            output.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    /// Run a git command ignoring output (for non-critical ops).
    fn git_ok(repo_dir: &Path, args: &[&str]) {
        let _ = Command::new("git")
            .args(args)
            .current_dir(repo_dir)
            .output()
            .expect("git command should succeed");
    }

    fn setup_basic_repo() -> TempDir {
        let temp_dir = tempdir().expect("Failed to create temp dir");
        let repo_path = temp_dir.path();

        // Init repo with master branch
        git_ok(repo_path, &["init", "--initial-branch=master"]);
        git_ok(repo_path, &["config", "user.name", "Test"]);
        git_ok(repo_path, &["config", "user.email", "test@example.com"]);

        // Initial commit
        fs::write(repo_path.join("test_file.txt"), "Initial content\n")
            .expect("Failed to write test file");
        git_ok(repo_path, &["add", "test_file.txt"]);
        git_ok(repo_path, &["commit", "-m", "Initial commit"]);

        temp_dir
    }

    /// Creates a repo with a main branch and a new branch off of it.
    fn setup_basic_repo_with_branch(new_branch: &str) -> TempDir {
        let temp_dir = setup_basic_repo();
        git_ok(temp_dir.path(), &["branch", new_branch, "master"]);
        temp_dir
    }

    fn make_commit(repo_path: &Path, file_content: &str, message: &str) {
        fs::write(repo_path.join("test_file.txt"), file_content)
            .expect("Failed to write test file");
        git_ok(repo_path, &["add", "test_file.txt"]);
        git_ok(repo_path, &["commit", "-m", message]);
    }

    fn checkout_branch(repo_path: &Path, branch: &str) {
        git_ok(repo_path, &["checkout", branch]);
    }

    // ─────────────────
    // Tests
    // ─────────────────

    #[test]
    fn test_get_git_log_between_branches() {
        let temp_dir = setup_basic_repo_with_branch("development");
        let repo_path = temp_dir.path();

        // Checkout development and make two commits
        checkout_branch(repo_path, "development");
        make_commit(repo_path, "Commit 1\n", "First dev commit");
        make_commit(repo_path, "Commit 2\n", "Second dev commit");

        // Act
        let log = get_git_log(repo_path, "master", "development")
            .unwrap()
            .unwrap();

        // Assert
        assert!(log.contains("First dev commit"));
        assert!(log.contains("Second dev commit"));
        assert!(!log.contains("Initial commit"));
    }

    #[test]
    fn test_get_git_diff_no_changes() {
        let temp_dir = setup_basic_repo();
        let repo_path = temp_dir.path();
        let diff = get_git_diff(repo_path).expect("Failed to get git diff");
        assert!(diff.is_none());
    }

    #[test]
    fn test_get_git_diff_unstaged_only() {
        let temp_dir = setup_basic_repo();
        let repo_path = temp_dir.path();
        let file_path = repo_path.join("test_file.txt");

        fs::write(&file_path, "Unstaged content\n").unwrap();

        // Act
        let diff = get_git_diff(repo_path).unwrap().unwrap();
        println!("Generated diff:\n---\n{}---", diff);

        // Assert
        assert!(diff.contains("--- Unstaged Changes ---"));
        assert!(!diff.contains("--- Staged Changes ---"));
        assert!(diff.contains("-Initial content\n+Unstaged content"));
    }

    #[test]
    fn test_get_git_log_correctly_updates_branch_ref() {
        let temp_dir = setup_basic_repo_with_branch("development");
        let repo_path = temp_dir.path();

        checkout_branch(repo_path, "development");
        make_commit(repo_path, "Commit 1\n", "First dev commit");
        make_commit(repo_path, "Commit 2\n", "Second dev commit");

        // Act
        let log = get_git_log(repo_path, "master", "development")
            .expect("Failed to get git log between branches")
            .expect("Expected log to be present");

        // Assert
        println!("Generated git log:\n{}", log);
        assert!(log.contains("First dev commit"));
        assert!(log.contains("Second dev commit"));
        assert!(!log.contains("Initial commit"));
    }

    #[test]
    fn test_diff_non_existent_branch() {
        let temp_dir = setup_basic_repo();
        let repo_path = temp_dir.path();
        let result = get_git_diff_between_branches(repo_path, "master", "non-existent-branch");
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Branch non-existent-branch doesn't exist")
        );
    }

    #[test]
    fn test_get_git_diff() {
        let temp_dir = TempDir::new().expect("Failed to create temp dir");
        let repo_path = temp_dir.path();

        // Init repo
        git_ok(repo_path, &["init"]);
        git_ok(repo_path, &["config", "user.name", "Test"]);
        git_ok(repo_path, &["config", "user.email", "test@example.com"]);

        // Initial file + commit
        fs::write(repo_path.join("test_file.txt"), "Initial content")
            .expect("Failed to write test file");
        git_ok(repo_path, &["add", "test_file.txt"]);
        git_ok(repo_path, &["commit", "-m", "Initial commit"]);

        // Modify the file and stage it
        fs::write(repo_path.join("test_file.txt"), "Modified content")
            .expect("Failed to modify test file");
        git_ok(repo_path, &["add", "test_file.txt"]);

        // Get the diff
        let diff = get_git_diff(repo_path)
            .expect("Failed to get git diff")
            .expect("Expected diff to be present");

        println!("Generated diff:\n{}", diff);
        assert!(diff.contains("Modified content"));
    }

    #[test]
    fn test_get_git_diff_between_branches() {
        let temp_dir = setup_basic_repo_with_branch("development");
        let repo_path = temp_dir.path();

        checkout_branch(repo_path, "development");
        make_commit(
            repo_path,
            "Content in new branch\n",
            "New commit in branch development",
        );

        // Act
        let diff = get_git_diff_between_branches(repo_path, "master", "development")
            .unwrap()
            .unwrap();
        println!("Generated diff:\n---\n{}---", diff);

        // Assert
        assert!(diff.contains("-Initial content\n+Content in new branch"));
    }

    #[test]
    fn test_get_git_log() {
        let temp_dir = setup_basic_repo_with_branch("development");
        let repo_path = temp_dir.path();

        checkout_branch(repo_path, "development");
        make_commit(
            repo_path,
            "Content in development\n",
            "First commit in development",
        );
        make_commit(
            repo_path,
            "Second content in development\n",
            "Second commit in development",
        );

        // Get the git log between branches
        let log = get_git_log(repo_path, "master", "development")
            .expect("Failed to get git log between branches")
            .expect("Expected log to be present");

        println!("Generated git log:\n{}", log);

        assert!(log.contains("First commit in development"));
        assert!(log.contains("Second commit in development"));
    }

    #[test]
    fn test_get_git_diff_with_staged_and_unstaged_changes() {
        let temp_dir = setup_basic_repo();
        let repo_path = temp_dir.path();

        // Stage content
        fs::write(repo_path.join("test_file.txt"), "Staged content\n").unwrap();
        git_ok(repo_path, &["add", "test_file.txt"]);
        // Leave unstaged changes
        fs::write(repo_path.join("test_file.txt"), "Unstaged content\n").unwrap();

        // Act
        let diff = get_git_diff(repo_path).unwrap().unwrap();
        println!("Generated diff:\n---\n{}---", diff);

        // Assert
        assert!(diff.contains("--- Staged Changes ---"));
        assert!(diff.contains("-Initial content"));
        assert!(diff.contains("+Staged content"));

        assert!(diff.contains("--- Unstaged Changes ---"));
        assert!(diff.contains("-Staged content"));
        assert!(diff.contains("+Unstaged content"));
    }

    #[test]
    fn test_git_error_is_send_sync() {
        let temp_dir = tempdir().unwrap();
        let path = temp_dir.path().to_path_buf();

        let handle = std::thread::spawn(move || get_git_diff(&path));
        let result = handle.join().unwrap();

        assert!(result.is_err());
        let err = result.unwrap_err();

        assert!(matches!(
            err,
            code2prompt_core::domain::git::GitError::RepoNotFound(_)
        ));
    }
}
