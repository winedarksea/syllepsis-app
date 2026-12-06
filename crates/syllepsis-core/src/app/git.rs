//! Git convenience commands for deliberate book snapshots.
//!
//! Git is intentionally treated as an installed external tool, not a library dependency or a
//! bundled runtime. Complex failures are surfaced so users can switch to a terminal.
//!
//! Every command except `init` requires the book folder to be its own repository root. A book
//! nested inside an enclosing repository is refused instead of pathspec-limiting each command:
//! `push`/`pull` act on the whole enclosing repository and cannot be scoped to a folder, and
//! `git status` paths there are relative to the enclosing root, so no partial support is safe.
//! `git init` in the book folder turns such a book into its own repository.

#[path = "git_privacy.rs"]
pub mod privacy;

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::storage::{layout, Book, NoteStore};

/// Paths passed to one `git rm` invocation, keeping the command line far below Windows' ~32K
/// character limit even for long note ids.
const GIT_PATH_ARGUMENTS_PER_INVOCATION: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitStatusDto {
    pub available: bool,
    pub version: Option<String>,
    pub is_repository: bool,
    pub branch: Option<String>,
    pub changed_files: Vec<GitChangedFile>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitChangedFile {
    pub path: String,
    pub status: String,
    pub stage_by_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCommandReport {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub hint: Option<String>,
}

pub fn git_status(book: &Book) -> CoreResult<GitStatusDto> {
    git_status_with_bin(book, "git")
}

pub fn git_stage_commit(
    book: &Book,
    selected_paths: &[String],
    message: &str,
) -> CoreResult<GitCommandReport> {
    git_stage_commit_with_bin(book, "git", selected_paths, message)
}

pub fn git_init(book: &Book) -> CoreResult<GitCommandReport> {
    run_git_report(&book.root, "git", &["init"])
}

pub fn git_push(book: &Book) -> CoreResult<GitCommandReport> {
    git_push_with_bin(book, "git")
}

pub fn git_pull(book: &Book) -> CoreResult<GitCommandReport> {
    ensure_book_is_repository_root(book, "git")?;
    run_git_report(&book.root, "git", &["pull"])
}

fn git_status_with_bin(book: &Book, git_bin: &str) -> CoreResult<GitStatusDto> {
    let version = match run_git(&book.root, git_bin, &["--version"]) {
        Ok(output) => output.stdout.trim().to_string(),
        Err(error) => {
            return Ok(GitStatusDto {
                available: false,
                version: None,
                is_repository: false,
                branch: None,
                changed_files: Vec::new(),
                error: Some(error.to_string()),
            });
        }
    };
    let not_own_repository = |error: String| GitStatusDto {
        available: true,
        version: Some(version.clone()),
        is_repository: false,
        branch: None,
        changed_files: Vec::new(),
        error: Some(error),
    };
    match repository_toplevel(book, git_bin)? {
        None => return Ok(not_own_repository(NOT_A_REPOSITORY.to_string())),
        Some(toplevel) if !same_directory(&toplevel, &book.root) => {
            return Ok(not_own_repository(nested_repository_message(&toplevel)));
        }
        Some(_) => {}
    }

    let branch = run_git(&book.root, git_bin, &["branch", "--show-current"])
        .ok()
        .map(|output| output.stdout.trim().to_string())
        .filter(|branch| !branch.is_empty());
    let ignored_private_paths =
        privacy::refresh_private_gitignore_with_bin(book, git_bin)?.excluded_paths;
    let changed_files = parse_status(
        &run_git(&book.root, git_bin, &["status", "--porcelain=v1"])?.stdout,
        &ignored_private_paths,
    );
    Ok(GitStatusDto {
        available: true,
        version: Some(version),
        is_repository: true,
        branch,
        changed_files,
        error: None,
    })
}

fn git_stage_commit_with_bin(
    book: &Book,
    git_bin: &str,
    selected_paths: &[String],
    message: &str,
) -> CoreResult<GitCommandReport> {
    if message.trim().is_empty() {
        return Err(CoreError::Sync("git commit message is required".into()));
    }
    ensure_book_is_repository_root(book, git_bin)?;
    // A conflicted pull leaves conflict markers in the working files; committing them would
    // publish a half-merged note, so the conflict must be resolved first.
    let unmerged = unmerged_paths(&book.root, git_bin)?;
    if !unmerged.is_empty() {
        return Err(CoreError::Sync(format!(
            "resolve the merge conflict before committing; still unmerged: {}",
            unmerged.join(", ")
        )));
    }
    // Refreshing also untracks newly withheld files; their staged removals go into this commit.
    let ignored_private_paths =
        privacy::refresh_private_gitignore_with_bin(book, git_bin)?.excluded_paths;
    let staged_private_removals =
        staged_deletions_among(&book.root, git_bin, &ignored_private_paths)?;
    if selected_paths.is_empty() && staged_private_removals.is_empty() {
        return Err(CoreError::Sync("select at least one path to commit".into()));
    }
    let ignored_private_paths = ignored_private_paths
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();

    let allowed = book
        .store
        .read_all_notes()?
        .into_iter()
        .map(|note| layout::note_filename(&note.id))
        .chain([
            layout::BOOK_META_FILE.to_string(),
            layout::CONFIG_FILE.to_string(),
            ".gitignore".to_string(),
        ])
        .collect::<BTreeSet<_>>();

    let paths = selected_paths
        .iter()
        .filter(|path| {
            allowed.contains(path.as_str()) && !ignored_private_paths.contains(path.as_str())
        })
        .cloned()
        .collect::<Vec<_>>();
    if paths.is_empty() && staged_private_removals.is_empty() {
        return Err(CoreError::Sync(
            "selected paths did not include any commit-safe note files".into(),
        ));
    }

    if !paths.is_empty() {
        let mut add_args = vec!["--literal-pathspecs", "add", "--"];
        add_args.extend(paths.iter().map(String::as_str));
        run_git_report(&book.root, git_bin, &add_args)?;
    }
    // No pathspec on purpose: `git commit -- <paths>` re-adds listed files from the working tree,
    // which would re-track a just-untracked private note. The repository is the book itself
    // (checked above), so the index holds only book files.
    run_git_report(&book.root, git_bin, &["commit", "-m", message.trim()])
}

fn git_push_with_bin(book: &Book, git_bin: &str) -> CoreResult<GitCommandReport> {
    ensure_book_is_repository_root(book, git_bin)?;
    let ignored_private_paths =
        privacy::refresh_private_gitignore_with_bin(book, git_bin)?.excluded_paths;
    let committed_private_paths =
        head_tracked_paths_among(&book.root, git_bin, &ignored_private_paths)?;
    if !committed_private_paths.is_empty() {
        return Err(CoreError::Sync(format!(
            "refusing to push: the latest commit still contains private files ({}). They were \
             removed from the git index (the files stay on disk); commit once so the branch stops \
             carrying them, then push. Earlier commits keep their old content: git history is not \
             rewritten.",
            committed_private_paths.join(", ")
        )));
    }
    run_git_report(&book.root, git_bin, &["push"])
}

const NOT_A_REPOSITORY: &str = "book folder is not a git repository";

fn nested_repository_message(toplevel: &Path) -> String {
    format!(
        "book folder is inside the git repository at {}; Syllepsis only runs git for a book that \
         is its own repository root, so a commit or push never carries files outside the book. \
         Run git init in the book folder to give it its own repository.",
        toplevel.display()
    )
}

/// The enclosing work tree's root, or `None` when the book folder is not inside a repository.
fn repository_toplevel(book: &Book, git_bin: &str) -> CoreResult<Option<PathBuf>> {
    let output = run_git(&book.root, git_bin, &["rev-parse", "--show-toplevel"])?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(
        output.stdout.trim_end_matches(['\n', '\r']),
    )))
}

fn same_directory(left: &Path, right: &Path) -> bool {
    // Git reports the resolved path (e.g. `/private/var/...` on macOS), so compare canonically.
    matches!(
        (left.canonicalize(), right.canonicalize()),
        (Ok(left), Ok(right)) if left == right
    )
}

/// True when the book folder is the root of its own git work tree.
pub(crate) fn book_is_repository_root(book: &Book, git_bin: &str) -> CoreResult<bool> {
    Ok(repository_toplevel(book, git_bin)?
        .is_some_and(|toplevel| same_directory(&toplevel, &book.root)))
}

fn ensure_book_is_repository_root(book: &Book, git_bin: &str) -> CoreResult<()> {
    match repository_toplevel(book, git_bin)? {
        None => Err(CoreError::Sync(NOT_A_REPOSITORY.to_string())),
        Some(toplevel) if same_directory(&toplevel, &book.root) => Ok(()),
        Some(toplevel) => Err(CoreError::Sync(nested_repository_message(&toplevel))),
    }
}

/// Remove every `candidate_paths` entry that is currently tracked from the index (`git rm
/// --cached`), returning the ones removed. Working files are never touched; `--force` only skips
/// git's "staged content differs" check, which guards index snapshots, not the file on disk.
pub(crate) fn remove_tracked_paths_from_index(
    repository_root: &Path,
    git_bin: &str,
    candidate_paths: &[String],
) -> CoreResult<Vec<String>> {
    if candidate_paths.is_empty() {
        return Ok(Vec::new());
    }
    let tracked_listing = run_git_report(repository_root, git_bin, &["ls-files", "-z"])?.stdout;
    let tracked: HashSet<&str> = split_nul_separated(&tracked_listing).collect();
    let to_untrack: Vec<String> = candidate_paths
        .iter()
        .filter(|path| tracked.contains(path.as_str()))
        .cloned()
        .collect();
    for chunk in to_untrack.chunks(GIT_PATH_ARGUMENTS_PER_INVOCATION) {
        let mut args = vec![
            "--literal-pathspecs",
            "rm",
            "--cached",
            "--force",
            "--quiet",
            "--",
        ];
        args.extend(chunk.iter().map(String::as_str));
        run_git_report(repository_root, git_bin, &args)?;
    }
    Ok(to_untrack)
}

/// Paths with an unresolved merge conflict in the index.
fn unmerged_paths(repository_root: &Path, git_bin: &str) -> CoreResult<Vec<String>> {
    let listing = run_git_report(
        repository_root,
        git_bin,
        &["diff", "--name-only", "-z", "--diff-filter=U"],
    )?
    .stdout;
    Ok(split_nul_separated(&listing)
        .map(str::to_string)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect())
}

/// `candidates` whose deletion is staged (in `HEAD`, gone from the index).
fn staged_deletions_among(
    repository_root: &Path,
    git_bin: &str,
    candidates: &[String],
) -> CoreResult<Vec<String>> {
    if !head_exists(repository_root, git_bin)? {
        return Ok(Vec::new());
    }
    let listing = run_git_report(
        repository_root,
        git_bin,
        &["diff", "--cached", "--name-only", "-z", "--diff-filter=D"],
    )?
    .stdout;
    Ok(intersect_listing(&listing, candidates))
}

/// `candidates` present in the `HEAD` commit's tree.
fn head_tracked_paths_among(
    repository_root: &Path,
    git_bin: &str,
    candidates: &[String],
) -> CoreResult<Vec<String>> {
    if candidates.is_empty() || !head_exists(repository_root, git_bin)? {
        return Ok(Vec::new());
    }
    let listing = run_git_report(
        repository_root,
        git_bin,
        &["ls-tree", "-r", "-z", "--name-only", "HEAD"],
    )?
    .stdout;
    Ok(intersect_listing(&listing, candidates))
}

fn head_exists(repository_root: &Path, git_bin: &str) -> CoreResult<bool> {
    Ok(run_git(
        repository_root,
        git_bin,
        &["rev-parse", "--verify", "--quiet", "HEAD"],
    )?
    .status
    .success())
}

fn intersect_listing(nul_separated_listing: &str, candidates: &[String]) -> Vec<String> {
    let listed: HashSet<&str> = split_nul_separated(nul_separated_listing).collect();
    candidates
        .iter()
        .filter(|path| listed.contains(path.as_str()))
        .cloned()
        .collect()
}

fn split_nul_separated(listing: &str) -> impl Iterator<Item = &str> {
    listing.split('\0').filter(|entry| !entry.is_empty())
}

/// Porcelain v1 `XY` codes of an unresolved merge conflict.
fn is_unmerged_status(code: &str) -> bool {
    matches!(code, "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU")
}

fn parse_status(status: &str, ignored_private_paths: &[String]) -> Vec<GitChangedFile> {
    let ignored = ignored_private_paths
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    status
        .lines()
        .filter_map(|line| {
            if line.len() < 4 || !line.is_char_boundary(2) {
                return None;
            }
            let code = &line[..2];
            let path = line[3..].trim().to_string();
            let stage_by_default = path.ends_with(".md")
                && !path.starts_with("_")
                && !path.contains(".conflict-")
                && !is_unmerged_status(code)
                && !ignored.contains(path.as_str());
            Some(GitChangedFile {
                path,
                status: code.trim().to_string(),
                stage_by_default,
            })
        })
        .collect()
}

fn run_git_report(cwd: &Path, git_bin: &str, args: &[&str]) -> CoreResult<GitCommandReport> {
    let output = run_git(cwd, git_bin, args)?;
    if !output.status.success() {
        return Err(CoreError::Sync(format!(
            "git {} failed with status {}\nstdout:\n{}\nstderr:\n{}\n{}",
            args.join(" "),
            output.status,
            output.stdout,
            output.stderr,
            git_hint(&output.stderr).unwrap_or_default()
        )));
    }
    Ok(GitCommandReport {
        command: format!("git {}", args.join(" ")),
        stdout: output.stdout,
        stderr: output.stderr,
        hint: None,
    })
}

struct GitOutput {
    status: std::process::ExitStatus,
    stdout: String,
    stderr: String,
}

fn run_git(cwd: &Path, git_bin: &str, args: &[&str]) -> CoreResult<GitOutput> {
    let output = Command::new(git_bin)
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| CoreError::Sync(format!("run git {}: {e}", args.join(" "))))?;
    Ok(GitOutput {
        status: output.status,
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn git_hint(stderr: &str) -> Option<String> {
    let lower = stderr.to_lowercase();
    if lower.contains("merge conflict") || lower.contains("conflict") {
        Some("Resolve the conflict in a terminal or dedicated Git client, then retry.".to_string())
    } else if lower.contains("no upstream") {
        Some("Set an upstream branch from the command line, then retry push.".to_string())
    } else if lower.contains("not possible to fast-forward") {
        Some("Pull/rebase from the command line, then retry.".to_string())
    } else {
        None
    }
}

#[cfg(test)]
#[path = "git_test_support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "git_tests_safety.rs"]
mod tests_safety;
