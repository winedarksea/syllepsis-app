//! Shared fixtures for the git command tests: temp repositories with a local identity.

use std::path::Path;

use super::{run_git, run_git_report};
use crate::storage::Book;

/// True when a `git` binary is installed; tests skip (return early) otherwise.
pub(crate) fn git_is_installed() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// `git init` at `root` with a throwaway identity and a fixed default branch name.
pub(crate) fn init_repository(root: &Path) {
    run_git_report(root, "git", &["init", "-q", "-b", "main"]).unwrap();
    run_git_report(root, "git", &["config", "user.email", "test@example.com"]).unwrap();
    run_git_report(root, "git", &["config", "user.name", "Test"]).unwrap();
    run_git_report(root, "git", &["config", "commit.gpgsign", "false"]).unwrap();
}

/// A fresh book that is its own git repository. `None` when git is not installed.
pub(crate) fn book_in_own_repository() -> Option<(tempfile::TempDir, Book)> {
    if !git_is_installed() {
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("b"), "B").unwrap();
    init_repository(&book.root);
    Some((dir, book))
}

/// Run git in `root` and return stdout, panicking on failure.
pub(crate) fn git_stdout(root: &Path, args: &[&str]) -> String {
    run_git_report(root, "git", args).unwrap().stdout
}

/// Paths tracked in the index of the repository at `root`.
pub(crate) fn tracked_files(root: &Path) -> Vec<String> {
    git_stdout(root, &["ls-files"])
        .lines()
        .map(str::to_string)
        .collect()
}

/// Paths in the `HEAD` commit's tree.
pub(crate) fn head_files(root: &Path) -> Vec<String> {
    let output = run_git(root, "git", &["ls-tree", "-r", "--name-only", "HEAD"]).unwrap();
    output.stdout.lines().map(str::to_string).collect()
}
