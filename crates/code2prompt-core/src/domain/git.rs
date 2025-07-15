use std::fmt;
use std::path::{Path, PathBuf};

use gix::bstr::ByteSlice;
use gix::{Repository, discover};
use similar::{ChangeTag, TextDiff};

#[cfg(feature = "logging")]
use tracing::info;

/// A structured error for git operations within this application.
#[derive(Debug)]
pub enum GitError {
    RepoNotFound(String),
    BranchMissing(String),
    Operation(String),
    Other(String),
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitError::RepoNotFound(p) => write!(f, "Git repository not found at path: {}", p),
            GitError::BranchMissing(b) => write!(f, "Branch {} doesn't exist", b),
            GitError::Operation(e) => write!(f, "Git operation failed: {}", e),
            GitError::Other(msg) => write!(f, "Unexpected error: {}", msg),
        }
    }
}

impl std::error::Error for GitError {}

/// Lightweight wrapper around a gix Repository with a stable error type.
pub struct GitRepo {
    #[allow(dead_code)]
    path: PathBuf,
    repo: Repository,
}

impl GitRepo {
    pub fn open(path: impl Into<PathBuf>) -> std::result::Result<Self, GitError> {
        let path = path.into();
        let repo = discover(&path)
            .map_err(|e| GitError::RepoNotFound(format!("{} ({})", path.display(), e)))?;
        Ok(Self { path, repo })
    }

    /// Generates combined staged/unstaged diff.
    ///
    /// Uses the system `git` binary to generate diffs. This is robust and handles
    /// attributes, excludes, and binary files correctly.
    pub fn diff(&self) -> std::result::Result<Option<String>, GitError> {
        // 1. Check if git is available
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_err()
        {
            #[cfg(feature = "logging")]
            info!("'git' command not found; skipping workdir diff");
            return Ok(None);
        }

        let mut combined_diff = String::new();

        // Helper to run git diff
        let run_diff =
            |args: &[&str], header: &str| -> std::result::Result<Option<String>, GitError> {
                let output = std::process::Command::new("git")
                    .args(args)
                    .current_dir(&self.path)
                    .output()
                    .map_err(|e| GitError::Operation(format!("Failed to execute git: {}", e)))?;

                if !output.status.success() {
                    // If git fails (e.g. no commits yet), just return None implies no diff
                    return Ok(None);
                }

                let text = String::from_utf8_lossy(&output.stdout);
                if text.trim().is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(format!("--- {} ---\n{}", header, text)))
                }
            };

        // 2. Get Staged Changes (Index vs HEAD)
        if let Some(staged) = run_diff(&["diff", "--cached"], "Staged Changes")? {
            combined_diff.push_str(&staged);
            combined_diff.push('\n');
        }

        // 3. Get Unstaged Changes (Workdir vs Index)
        if let Some(unstaged) = run_diff(&["diff"], "Unstaged Changes")? {
            combined_diff.push_str(&unstaged);
        }

        if combined_diff.is_empty() {
            Ok(None)
        } else {
            Ok(Some(combined_diff))
        }
    }

    /// Generates a git diff between two branches using `gix` for tree traversal
    /// and `similar` for text diffing.
    pub fn diff_between(
        &self,
        branch1: &str,
        branch2: &str,
    ) -> std::result::Result<Option<String>, GitError> {
        self.validate_branches(branch1, branch2)?;

        // 1. Resolve trees for both branches
        let tree1 = self
            .repo
            .rev_parse_single(branch1)
            .map_err(|e| GitError::Operation(e.to_string()))?
            .object()
            .map_err(|e| GitError::Operation(e.to_string()))?
            .peel_to_tree()
            .map_err(|e| GitError::Operation(e.to_string()))?;

        let tree2 = self
            .repo
            .rev_parse_single(branch2)
            .map_err(|e| GitError::Operation(e.to_string()))?
            .object()
            .map_err(|e| GitError::Operation(e.to_string()))?
            .peel_to_tree()
            .map_err(|e| GitError::Operation(e.to_string()))?;

        let mut diff_output = String::new();

        // Helper to fetch blob content
        let get_blob_content = |id: gix::hash::ObjectId| -> String {
            self.repo
                .find_object(id)
                .map(|o| o.detach().data)
                .map(|v| String::from_utf8_lossy(&v).into_owned())
                .unwrap_or_default()
        };

        // 2. Compare trees using a visitor
        tree1
            .changes()
            .map_err(|e| GitError::Operation(e.to_string()))?
            .for_each_to_obtain_tree(&tree2, |change| {
                use gix::object::tree::diff::Action;
                use gix::object::tree::diff::Change;

                let (location, old_content, new_content) = match change {
                    Change::Modification {
                        location,
                        previous_id,
                        id,
                        ..
                    } => (
                        location,
                        get_blob_content(previous_id.detach()),
                        get_blob_content(id.detach()),
                    ),
                    Change::Addition { location, id, .. } => {
                        (location, String::new(), get_blob_content(id.detach()))
                    }
                    Change::Deletion { location, id, .. } => {
                        (location, get_blob_content(id.detach()), String::new())
                    }
                    Change::Rewrite {
                        source_location: _,
                        source_id,
                        location,
                        id,
                        ..
                    } => (
                        location,
                        get_blob_content(source_id.detach()),
                        get_blob_content(id.detach()),
                    ),
                };

                let path_str = location.to_str_lossy();
                let text_diff = TextDiff::from_lines(&old_content, &new_content);

                if text_diff.ratio() < 1.0 {
                    diff_output.push_str(&format!("--- a/{}\n+++ b/{}\n", path_str, path_str));
                    for group in text_diff.grouped_ops(3) {
                        for op in group {
                            for change in text_diff.iter_changes(&op) {
                                let sign = match change.tag() {
                                    ChangeTag::Delete => "-",
                                    ChangeTag::Insert => "+",
                                    ChangeTag::Equal => " ",
                                };
                                diff_output.push_str(&format!("{}{}", sign, change));
                            }
                        }
                    }
                }

                // gix ≥0.88 callbacks must fail with the type-erased `gix_error::Exn`
                // (re-exported as `gix::Exn`), not `Box<dyn Error>`.
                Ok::<_, gix::Exn>(Action::Continue(()))
            })
            .map_err(|e| GitError::Operation(e.to_string()))?;

        #[cfg(feature = "logging")]
        info!("Generated git diff between branches successfully");

        if diff_output.is_empty() {
            Ok(None)
        } else {
            Ok(Some(diff_output))
        }
    }

    /// Retrieves the git log between two branches (commits reachable from b2 but not b1).
    pub fn log_between(
        &self,
        branch1: &str,
        branch2: &str,
    ) -> std::result::Result<Option<String>, GitError> {
        self.validate_branches(branch1, branch2)?;

        // 1. Resolve endpoints to ObjectIds
        let from = self
            .repo
            .rev_parse_single(branch1)
            .map_err(|e| GitError::Operation(format!("Failed to parse {}: {}", branch1, e)))?
            .detach();

        let to = self
            .repo
            .rev_parse_single(branch2)
            .map_err(|e| GitError::Operation(format!("Failed to parse {}: {}", branch2, e)))?
            .detach();

        // 2. Configure the graph traversal
        let walk = self
            .repo
            .rev_walk(Some(to))
            .all()
            .map_err(|e| GitError::Operation(e.to_string()))?;

        let mut log_text = String::new();

        for res in walk {
            let info = res.map_err(|e| GitError::Operation(e.to_string()))?;
            let oid = info.id;

            // Manual exclusion check
            if oid == from {
                break;
            }

            let commit = self
                .repo
                .find_object(oid)
                .map_err(|e| GitError::Operation(format!("Object lookup failed: {}", e)))?
                .into_commit();

            let short_id = oid.to_hex_with_len(7).to_string();
            let msg = commit
                .message()
                .map(|m| m.summary().as_ref().to_str_lossy().into_owned())
                .unwrap_or_else(|_| "No message".to_string());

            log_text.push_str(&format!("{} - {}\n", short_id, msg));
        }

        #[cfg(feature = "logging")]
        info!("Retrieved git log successfully");

        if log_text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(log_text))
        }
    }

    fn validate_branches<'a>(
        &self,
        branch1: &'a str,
        branch2: &'a str,
    ) -> std::result::Result<(&'a str, &'a str), GitError> {
        for b in [branch1, branch2] {
            if self.repo.rev_parse_single(b).is_err() {
                return Err(GitError::BranchMissing(b.to_string()));
            }
        }
        Ok((branch1, branch2))
    }
}

/// Helper function wrappers
pub fn get_git_diff(repo_path: &Path) -> std::result::Result<Option<String>, GitError> {
    let repo = GitRepo::open(repo_path)?;
    repo.diff()
}

pub fn get_git_diff_between_branches(
    repo_path: &Path,
    branch1: &str,
    branch2: &str,
) -> std::result::Result<Option<String>, GitError> {
    let repo = GitRepo::open(repo_path)?;
    repo.diff_between(branch1, branch2)
}

pub fn get_git_log(
    repo_path: &Path,
    branch1: &str,
    branch2: &str,
) -> std::result::Result<Option<String>, GitError> {
    let repo = GitRepo::open(repo_path)?;
    repo.log_between(branch1, branch2)
}
