//! Private notes and remotes: push never ships an unpushed commit carrying a withheld file, pull
//! never overwrites a withheld file on disk, and status / refresh never clear a merge conflict.

use std::path::Path;

use super::test_support::{book_in_own_repository, git_stdout, tracked_files};
use super::*;
use crate::app::lifecycle::set_note_private;
use crate::model::{Note, ObjectType};

fn saved_note(book: &Book, title: &str, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.into();
    book.save_note(&note).unwrap();
    note
}

/// A book in its own repository whose `main` tracks a bare `origin`, with `files` pushed.
fn book_with_remote(
    files_to_push: &[&str],
) -> Option<(tempfile::TempDir, Book, std::path::PathBuf)> {
    let (dir, book) = book_in_own_repository()?;
    let remote = dir.path().join("remote.git");
    git_stdout(
        dir.path(),
        &["init", "-q", "--bare", "-b", "main", "remote.git"],
    );
    git_stdout(
        &book.root,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    let mut add_args = vec!["add", "--"];
    add_args.extend(files_to_push);
    git_stdout(&book.root, &add_args);
    git_stdout(&book.root, &["commit", "-q", "-m", "initial"]);
    git_stdout(&book.root, &["push", "-q", "-u", "origin", "main"]);
    Some((dir, book, remote))
}

/// A second working clone of `remote` with a local identity.
fn second_clone(parent: &Path, remote: &Path) -> std::path::PathBuf {
    let clone = parent.join("device-b");
    git_stdout(
        parent,
        &[
            "clone",
            "-q",
            remote.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    git_stdout(&clone, &["config", "user.email", "b@example.com"]);
    git_stdout(&clone, &["config", "user.name", "B"]);
    git_stdout(&clone, &["config", "commit.gpgsign", "false"]);
    clone
}

fn remote_main(remote: &Path) -> String {
    git_stdout(remote, &["rev-parse", "main"])
}

#[test]
fn push_refuses_when_an_earlier_unpushed_commit_carries_a_now_private_note() {
    let Some((_dir, book, remote)) = book_with_remote(&[".gitignore"]) else {
        return;
    };
    let diary = saved_note(&book, "Diary", "PRIVATE-SENTINEL");
    let diary_file = layout::note_filename(&diary.id);
    git_stdout(&book.root, &["add", "--", &diary_file]);
    git_stdout(&book.root, &["commit", "-q", "-m", "add diary"]);
    set_note_private(&book, diary.id.as_str(), true).unwrap();
    git_stage_commit_with_bin(&book, "git", &[], "drop private note").unwrap();
    let remote_before = remote_main(&remote);

    let error = git_push_with_bin(&book, "git").unwrap_err().to_string();
    assert!(error.contains("refusing to push"), "got: {error}");
    assert!(error.contains(&diary_file), "got: {error}");
    assert!(error.contains("add diary"), "names the commit: {error}");
    assert_eq!(
        remote_main(&remote),
        remote_before,
        "nothing reached the remote"
    );
}

#[test]
fn push_proceeds_once_the_private_note_only_lives_in_already_pushed_commits() {
    let Some((_dir, book, remote)) = book_with_remote(&[".gitignore"]) else {
        return;
    };
    let diary = saved_note(&book, "Diary", "old text");
    let diary_file = layout::note_filename(&diary.id);
    git_stdout(&book.root, &["add", "--", &diary_file]);
    git_stdout(&book.root, &["commit", "-q", "-m", "add diary"]);
    git_stdout(&book.root, &["push", "-q"]);
    set_note_private(&book, diary.id.as_str(), true).unwrap();
    git_stage_commit_with_bin(&book, "git", &[], "drop private note").unwrap();

    git_push_with_bin(&book, "git").unwrap();
    assert_eq!(
        remote_main(&remote),
        git_stdout(&book.root, &["rev-parse", "HEAD"])
    );
}

#[test]
fn pull_refuses_when_incoming_commits_change_a_private_note_and_leaves_its_file_alone() {
    let Some((dir, book, remote)) = book_with_remote(&[".gitignore"]) else {
        return;
    };
    let mut secret = saved_note(&book, "Secret", "v1");
    let secret_file = layout::note_filename(&secret.id);
    git_stdout(&book.root, &["add", "--", &secret_file]);
    git_stdout(&book.root, &["commit", "-q", "-m", "add secret"]);
    git_stdout(&book.root, &["push", "-q"]);

    let device_b = second_clone(dir.path(), &remote);
    let remote_text = std::fs::read_to_string(device_b.join(&secret_file))
        .unwrap()
        .replace("v1", "remote v2 from B");
    std::fs::write(device_b.join(&secret_file), remote_text).unwrap();
    git_stdout(&device_b, &["commit", "-q", "-am", "edit on B"]);
    git_stdout(&device_b, &["push", "-q"]);

    secret.body = "PRIVATE local edits".into();
    book.save_note(&secret).unwrap();
    set_note_private(&book, secret.id.as_str(), true).unwrap();
    git_stage_commit_with_bin(&book, "git", &[], "drop private note").unwrap();
    let head_before = git_stdout(&book.root, &["rev-parse", "HEAD"]);

    let error = git_pull_with_bin(&book, "git").unwrap_err().to_string();
    assert!(error.contains("refusing to pull"), "got: {error}");
    assert!(error.contains(&secret_file), "got: {error}");
    let on_disk = std::fs::read_to_string(book.root.join(&secret_file)).unwrap();
    assert!(on_disk.contains("PRIVATE local edits"), "got: {on_disk}");
    assert_eq!(git_stdout(&book.root, &["rev-parse", "HEAD"]), head_before);
}

#[test]
fn pull_merges_incoming_public_changes() {
    let Some((dir, book, remote)) = book_with_remote(&[".gitignore"]) else {
        return;
    };
    let device_b = second_clone(dir.path(), &remote);
    std::fs::write(device_b.join("notes-from-b.txt"), "hello").unwrap();
    git_stdout(&device_b, &["add", "notes-from-b.txt"]);
    git_stdout(&device_b, &["commit", "-q", "-m", "from B"]);
    git_stdout(&device_b, &["push", "-q"]);

    git_pull_with_bin(&book, "git").unwrap();
    assert!(book.root.join("notes-from-b.txt").is_file());
}

/// Commit `note` on `main`, then make `main` and a side branch edit its body differently and
/// merge, leaving the file conflicted (the frontmatter itself still parses).
fn conflict_on(book: &Book, note: &Note) {
    let note_file = layout::note_filename(&note.id);
    let base = std::fs::read_to_string(book.root.join(&note_file)).unwrap();
    git_stdout(&book.root, &["add", "--", &note_file, ".gitignore"]);
    git_stdout(&book.root, &["commit", "-q", "-m", "base"]);
    git_stdout(&book.root, &["checkout", "-q", "-b", "other"]);
    std::fs::write(book.root.join(&note_file), base.replace("base", "theirs")).unwrap();
    git_stdout(&book.root, &["commit", "-q", "-am", "theirs"]);
    git_stdout(&book.root, &["checkout", "-q", "main"]);
    std::fs::write(book.root.join(&note_file), base.replace("base", "ours")).unwrap();
    git_stdout(&book.root, &["commit", "-q", "-am", "ours"]);
    let merge = run_git(&book.root, "git", &["merge", "other"]).unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
}

fn unmerged_index_entries(root: &Path) -> String {
    git_stdout(root, &["ls-files", "-u"])
}

#[test]
fn status_and_refresh_never_clear_the_conflict_on_a_private_note() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let note = saved_note(&book, "Shared", "base");
    set_note_private(&book, note.id.as_str(), true).unwrap();
    // Re-read so the stored file (with the private flag) is the merge base.
    conflict_on(&book, &note);
    let note_file = layout::note_filename(&note.id);
    assert!(!unmerged_index_entries(&book.root).is_empty());

    let status = git_status_with_bin(&book, "git").unwrap();
    let listed = status
        .changed_files
        .iter()
        .find(|file| file.path == note_file)
        .expect("conflicted file listed");
    assert_eq!(listed.status, "UU");
    assert!(!unmerged_index_entries(&book.root).is_empty());

    privacy::refresh_private_gitignore_with_bin(&book, "git", "commit").unwrap();
    assert!(
        !unmerged_index_entries(&book.root).is_empty(),
        "a flag-change refresh must not untrack a conflicted file"
    );

    let error = git_stage_commit_with_bin(&book, "git", &[], "conclude")
        .unwrap_err()
        .to_string();
    assert!(error.contains("unmerged"), "got: {error}");
}

#[test]
fn status_never_untracks_a_newly_private_note() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let diary = saved_note(&book, "Diary", "secret");
    let diary_file = layout::note_filename(&diary.id);
    git_stdout(&book.root, &["add", "--", &diary_file]);
    git_stdout(&book.root, &["commit", "-q", "-m", "first"]);
    set_note_private(&book, diary.id.as_str(), true).unwrap();

    let status = git_status_with_bin(&book, "git").unwrap();
    assert!(tracked_files(&book.root).contains(&diary_file));
    let listed = status
        .changed_files
        .iter()
        .find(|file| file.path == diary_file)
        .expect("modified private note listed");
    assert!(!listed.stage_by_default);
}

#[test]
fn unparseable_note_file_is_withheld_from_git() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let broken = saved_note(&book, "Broken", "text");
    let broken_file = layout::note_filename(&broken.id);
    // Frontmatter id still readable, the rest is not valid note YAML.
    let id_line = format!("id: {}", broken.id.as_str());
    std::fs::write(
        book.root.join(&broken_file),
        format!("---\n{id_line}\ntitle: [unclosed\n---\nbody\n"),
    )
    .unwrap();
    std::fs::write(book.root.join("id-less.md"), "no frontmatter at all\n").unwrap();
    book.store.refresh().unwrap();

    let withheld = privacy::git_withheld_paths(&book, "publish").unwrap();
    assert!(withheld.contains(&broken_file), "got: {withheld:?}");
    assert!(
        withheld.contains(&"id-less.md".to_string()),
        "got: {withheld:?}"
    );
}

#[test]
fn unparseable_commentary_and_world_files_are_withheld_from_git() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let broken_bytes = "---\nid: [unclosed\n---\nmaybe private\n";
    let skipped_files = ["_worlds/broken.md", "_commentary/broken.md"];
    for relative in skipped_files {
        let path = book.root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, broken_bytes).unwrap();
    }

    let withheld = privacy::git_withheld_paths(&book, "publish").unwrap();
    for relative in skipped_files {
        assert!(
            withheld.contains(&relative.to_string()),
            "got: {withheld:?}"
        );
    }
}

#[test]
fn commit_is_refused_while_a_category_file_is_unreadable_and_its_note_stays_uncommitted() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let mut note = saved_note(&book, "Tagged", "maybe private");
    note.categories = vec!["broken".to_string()];
    book.save_note(&note).unwrap();
    let note_file = layout::note_filename(&note.id);
    // Its `exclude_from_publish` flag, which would withhold the tagged note, cannot be read.
    let category_path = layout::categories_dir(&book.root).join("broken.md");
    std::fs::create_dir_all(category_path.parent().unwrap()).unwrap();
    std::fs::write(&category_path, "---\nname: [unclosed\n---\n").unwrap();

    let refused =
        git_stage_commit_with_bin(&book, "git", std::slice::from_ref(&note_file), "publish");

    let error = refused.expect_err("an unreadable category must refuse the publish");
    assert!(
        error.to_string().contains("_categories/broken.md"),
        "{error}"
    );
    assert!(!tracked_files(&book.root).contains(&note_file));
}

#[test]
fn unreadable_category_refusal_names_the_refused_git_operation() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let category_path = layout::categories_dir(&book.root).join("broken.md");
    std::fs::create_dir_all(category_path.parent().unwrap()).unwrap();
    std::fs::write(&category_path, "---\nname: [unclosed\n---\n").unwrap();

    let pull = privacy::git_withheld_paths(&book, "pull")
        .expect_err("pull must refuse")
        .to_string();
    assert!(pull.contains("refusing to pull while"), "{pull}");
    assert!(
        !pull.contains("publish"),
        "pull must not be reported as a publish: {pull}"
    );

    let status = git_status_with_bin(&book, "git")
        .expect_err("status must refuse")
        .to_string();
    assert!(
        status.contains("refusing to show git status while"),
        "{status}"
    );
}
