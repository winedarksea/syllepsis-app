//! Remote-facing git commands (push, pull) and the guards that keep publish-withheld files from
//! leaving the device or being overwritten by another device's version.

use std::path::Path;

use super::{
    ensure_book_is_repository_root, head_exists, intersect_listing, privacy, run_git,
    run_git_report, GitCommandReport,
};
use crate::error::{CoreError, CoreResult};
use crate::storage::Book;

/// Fetch, refuse when the incoming commits touch a withheld path, then integrate exactly the
/// commit that was checked. Git overwrites *ignored* working files without asking, so an
/// unchecked pull could replace a private note's text on disk with another device's version.
pub(super) fn git_pull_with_bin(book: &Book, git_bin: &str) -> CoreResult<GitCommandReport> {
    ensure_book_is_repository_root(book, git_bin)?;
    run_git_report(&book.root, git_bin, &["fetch"])?;
    let upstream_output = run_git(
        &book.root,
        git_bin,
        &["rev-parse", "--verify", "--quiet", "@{upstream}^{commit}"],
    )?;
    if !upstream_output.status.success() {
        return Err(CoreError::Sync(
            "the current branch has no upstream branch; set one from the command line \
             (git branch --set-upstream-to), then retry pull"
                .into(),
        ));
    }
    let upstream_commit = upstream_output.stdout.trim().to_string();
    let withheld_paths = privacy::git_withheld_paths(book, "pull")?;
    let incoming_private_paths =
        incoming_paths_among(&book.root, git_bin, &upstream_commit, &withheld_paths)?;
    if !incoming_private_paths.is_empty() {
        return Err(CoreError::Sync(format!(
            "refusing to pull: the incoming commits change private files ({}). Pulling would \
             overwrite their text on disk with the remote's version. Copy those files somewhere \
             safe first and pull from a terminal, or make the notes non-private, then retry.",
            incoming_private_paths.join(", ")
        )));
    }
    // Integrate the checked commit, not `@{u}` again: a second fetch could bring unchecked work.
    if pull_prefers_rebase(&book.root, git_bin)? {
        run_git_report(&book.root, git_bin, &["rebase", &upstream_commit])
    } else {
        run_git_report(
            &book.root,
            git_bin,
            &["merge", "--no-edit", &upstream_commit],
        )
    }
}

/// `pull.rebase` set to any rebasing mode; interactive mode runs as a plain rebase here.
fn pull_prefers_rebase(repository_root: &Path, git_bin: &str) -> CoreResult<bool> {
    let output = run_git(
        repository_root,
        git_bin,
        &["config", "--get", "pull.rebase"],
    )?;
    Ok(matches!(
        output.stdout.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "on" | "1" | "merges" | "interactive" | "i" | "m"
    ))
}

/// `candidates` that `incoming_commit` changes relative to its merge base with `HEAD` (or every
/// path in its tree when the branch has no commit yet).
fn incoming_paths_among(
    repository_root: &Path,
    git_bin: &str,
    incoming_commit: &str,
    candidates: &[String],
) -> CoreResult<Vec<String>> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let listing = if head_exists(repository_root, git_bin)? {
        let range = format!("HEAD...{incoming_commit}");
        run_git_report(
            repository_root,
            git_bin,
            &["diff", "--name-only", "-z", "--no-renames", &range],
        )?
        .stdout
    } else {
        tree_listing(repository_root, git_bin, incoming_commit)?
    };
    Ok(intersect_listing(&listing, candidates))
}

pub(super) fn git_push_with_bin(book: &Book, git_bin: &str) -> CoreResult<GitCommandReport> {
    ensure_book_is_repository_root(book, git_bin)?;
    let ignored_private_paths =
        privacy::refresh_private_gitignore_with_bin(book, git_bin, "push")?.excluded_paths;
    // `git push` sends every commit the remote lacks, not just `HEAD`, so each one is checked.
    let unpushed_commits_with_private_paths =
        unpushed_commits_carrying(&book.root, git_bin, &ignored_private_paths)?;
    if !unpushed_commits_with_private_paths.is_empty() {
        let head_commit = run_git_report(&book.root, git_bin, &["rev-parse", "HEAD"])?
            .stdout
            .trim()
            .to_string();
        let head_carries_private = unpushed_commits_with_private_paths
            .iter()
            .any(|carrier| carrier.commit == head_commit);
        let listing = unpushed_commits_with_private_paths
            .iter()
            .map(|carrier| {
                format!(
                    "{} \"{}\": {}",
                    &carrier.commit[..carrier.commit.len().min(10)],
                    carrier.subject,
                    carrier.private_paths.join(", ")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        let fix = if head_carries_private {
            "They were removed from the git index (the files stay on disk): commit once so the \
             branch stops carrying them, then push."
        } else {
            "Those commits must not be pushed. Rewrite them first, e.g. squash the unpushed work \
             into one commit with `git reset --soft @{u}` and commit again (the private files \
             are already out of the index), then push."
        };
        return Err(CoreError::Sync(format!(
            "refusing to push: unpushed commits contain private files ({listing}). {fix} Commits \
             already on the remote keep their old content: git history is not rewritten."
        )));
    }
    run_git_report(&book.root, git_bin, &["push"])
}

/// An unpushed commit whose tree holds withheld paths.
struct UnpushedCommitCarryingPrivatePaths {
    commit: String,
    subject: String,
    private_paths: Vec<String>,
}

/// Every commit reachable from `HEAD` but from no remote-tracking ref, with the `candidates` its
/// tree contains. Without any remote ref this is the whole history, which a first push would send.
fn unpushed_commits_carrying(
    repository_root: &Path,
    git_bin: &str,
    candidates: &[String],
) -> CoreResult<Vec<UnpushedCommitCarryingPrivatePaths>> {
    if candidates.is_empty() || !head_exists(repository_root, git_bin)? {
        return Ok(Vec::new());
    }
    let commits = run_git_report(
        repository_root,
        git_bin,
        &["log", "--format=%H %s", "HEAD", "--not", "--remotes"],
    )?
    .stdout;
    let mut carriers = Vec::new();
    for line in commits.lines() {
        let (commit, subject) = line.split_once(' ').unwrap_or((line, ""));
        let private_paths =
            intersect_listing(&tree_listing(repository_root, git_bin, commit)?, candidates);
        if !private_paths.is_empty() {
            carriers.push(UnpushedCommitCarryingPrivatePaths {
                commit: commit.to_string(),
                subject: subject.to_string(),
                private_paths,
            });
        }
    }
    Ok(carriers)
}

/// NUL-separated paths of every file in `commit`'s tree.
fn tree_listing(repository_root: &Path, git_bin: &str, commit: &str) -> CoreResult<String> {
    Ok(run_git_report(
        repository_root,
        git_bin,
        &["ls-tree", "-r", "-z", "--name-only", commit],
    )?
    .stdout)
}
