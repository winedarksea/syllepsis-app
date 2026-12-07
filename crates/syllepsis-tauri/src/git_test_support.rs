//! Git fixtures for the shell's git-exclusion tests.

use std::path::Path;

/// `git init` at `root`, panicking when git is missing or fails. These tests guard against
/// private notes reaching a commit, so a machine without git must fail them, not pass silently.
pub(crate) fn init_git_repository_or_fail(root: &Path) {
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .unwrap_or_else(|error| panic!("this test requires a runnable `git`: {error}"));
    assert!(status.success(), "`git init` failed in {}", root.display());
}

/// Paths `git add -A` would stage at `root`, i.e. what a terminal commit would pick up.
pub(crate) fn paths_staged_by_add_all(root: &Path) -> Vec<String> {
    let run = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap_or_else(|error| panic!("this test requires a runnable `git`: {error}"));
        assert!(output.status.success(), "git {args:?} failed: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    run(&["add", "-A"]);
    run(&["ls-files"]).lines().map(str::to_string).collect()
}
