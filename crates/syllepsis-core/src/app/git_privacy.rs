//! Keeping publish-withheld content out of git (privacy-security.md "Git"): the managed
//! `.gitignore` block and un-tracking files that were committed before they became private.
//!
//! What a git publish must not carry is exactly what the static-site publish withholds
//! ([`publish_withheld_set`](crate::app::publish::publish_withheld_set): excluded notes, PIN-locked
//! notes, excluded categories and their descendants, notes inside withheld sections), plus every
//! file that carries the same content: a Table note's `{id}.csv`, the withheld notes' commentary
//! (sealed or not), assets only withheld notes reference, pack manifests (and their conflict
//! copies) that name a withheld note or cannot be read, and the PIN keycheck. Note,
//! commentary and world files that fail to parse are withheld too (their privacy is unknown);
//! an unreadable category file refuses the whole computation, since its flags govern other files.
//!
//! `.gitignore` only stops *untracked* files from being added, so a file committed before it was
//! marked private is removed from the index with `git rm --cached` (the file on disk is never
//! touched). Git history is not rewritten: earlier commits still contain the old content.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::app::git;
use crate::app::image_assets::inline_asset_references_of;
use crate::error::{CoreError, CoreResult};
use crate::model::{Note, ObjectType, World};
use crate::publish::{self, withheld::PublishWithheldSet};
use crate::storage::{layout, write_atomic, Book, NoteStore};
use crate::sync::AssetRegistry;

/// File name of the book's git ignore rules, at the book root.
const GITIGNORE_FILE: &str = ".gitignore";

/// Outcome of refreshing the private-content git exclusion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct GitignoreReport {
    /// Book-relative paths now excluded from git (withheld notes and categories, their CSV data,
    /// commentary and withheld-only assets, unparseable note/commentary/world files, the PIN
    /// keycheck).
    pub excluded_paths: Vec<String>,
    /// Excluded paths that were still tracked and were just removed from the git index
    /// (`git rm --cached`). The files stay on disk; the next commit records their removal.
    #[serde(default)]
    pub untracked_paths: Vec<String>,
}

/// Rewrite the managed block of the book's `.gitignore` and, when the book folder is its own git
/// repository, untrack every excluded path that is still in the index. Idempotent; clearing every
/// exclusion removes the block.
pub fn refresh_private_gitignore(book: &Book) -> CoreResult<GitignoreReport> {
    refresh_private_gitignore_with_bin(book, "git", "update git exclusions")
}

/// [`refresh_private_gitignore`] for books under git (a `.git` entry at the book root), a no-op
/// returning `None` otherwise. Called after every exclude/private flag change so a commit made
/// from a terminal never picks up a newly withheld note.
pub fn refresh_private_gitignore_if_git_book(book: &Book) -> CoreResult<Option<GitignoreReport>> {
    if !book_root_has_git_entry(book) {
        return Ok(None);
    }
    refresh_private_gitignore(book).map(Some)
}

/// `operation` names the action in a refusal (see [`categories_refusing_unreadable_files`]).
pub(crate) fn refresh_private_gitignore_with_bin(
    book: &Book,
    git_bin: &str,
    operation: &str,
) -> CoreResult<GitignoreReport> {
    let excluded_paths = git_withheld_paths(book, operation)?;
    write_managed_gitignore_block(book, &excluded_paths)?;
    // A book nested inside an enclosing repository is refused by every git command, so its index
    // (the enclosing repo's) is left alone here too.
    let untracked_paths =
        if book_root_has_git_entry(book) && git::book_is_repository_root(book, git_bin)? {
            git::remove_tracked_paths_from_index(&book.root, git_bin, &excluded_paths)?
        } else {
            Vec::new()
        };
    Ok(GitignoreReport {
        excluded_paths,
        untracked_paths,
    })
}

fn book_root_has_git_entry(book: &Book) -> bool {
    // `.git` is a directory in a normal clone and a file in worktrees/submodules.
    book.root.join(".git").exists()
}

/// Every book-relative path a git publish must not carry, sorted and deduplicated.
pub(crate) fn git_withheld_paths(book: &Book, operation: &str) -> CoreResult<Vec<String>> {
    let notes = book.store.read_all_notes()?;
    let commentary = book.read_all_commentary_notes()?;
    let worlds = book.store.worlds()?;
    let withheld = publish::withheld::compute_publish_withheld_set(
        &notes,
        &crate::app::publish::categories_refusing_unreadable_files(book, operation)?,
    );

    let mut paths: BTreeSet<String> = BTreeSet::new();
    for note in notes.iter().filter(|note| withheld.withholds_note(note)) {
        // Not indexed means no file exists right now; the next refresh lists it once written.
        if let Some(relative_path) = book.store.note_relative_path(&note.id) {
            paths.insert(relative_path);
        }
        if layout::table_companion_csv_path(&book.root, &note.id).exists() {
            paths.insert(format!("{}.csv", note.id.as_str()));
        }
    }
    paths.extend(unparseable_note_paths(book, &notes));
    // Commentary and worlds were just rescanned above, so the skipped list is current.
    paths.extend(unparseable_commentary_and_world_paths(book));
    for child in commentary
        .iter()
        .filter(|child| commentary_parent_is_withheld(child, &withheld))
    {
        paths.insert(format!(
            "{}/{}",
            layout::COMMENTARY_DIR,
            layout::note_filename(&child.id)
        ));
    }
    for name in &withheld.category_names {
        paths.insert(format!(
            "{}/{}",
            layout::CATEGORIES_DIR,
            layout::category_filename(name)?
        ));
    }
    paths.extend(asset_paths_referenced_only_by_withheld(
        book,
        &notes,
        &commentary,
        &worlds,
        &withheld,
    )?);
    paths.extend(review_dir_file_paths(book)?);
    // Defence in depth: a PIN-locked note's snapshots are scrubbed at lock time, but any
    // withheld note's baseline is still a copy of its imported body.
    let withheld_note_ids: HashSet<&str> = notes
        .iter()
        .filter(|note| withheld.withholds_note(note))
        .map(|note| note.id.as_str())
        .collect();
    paths.extend(
        crate::app::pack_manifest_privacy::pack_manifest_paths_naming_withheld_notes(
            &book.root,
            &withheld_note_ids,
        )?,
    );
    // The PIN-lock keycheck (salt + hint) must never reach a public git publish, unconditionally.
    if layout::pinlock_path(&book.root).is_file() {
        paths.insert(layout::PINLOCK_FILE.to_string());
    }

    if let Some(bad) = paths.iter().find(|p| p.contains(['\n', '\r'])) {
        return Err(CoreError::InvalidBook(format!(
            "cannot exclude a path containing a line break from git: {bad:?}"
        )));
    }
    Ok(paths.into_iter().collect())
}

/// Every file under `_review/` (book-relative, `/`-separated). Review-queue decisions are app
/// bookkeeping, never public content, and a duplicate dismissal records that two notes are
/// related, so none of it goes into a git publish.
fn review_dir_file_paths(book: &Book) -> CoreResult<Vec<String>> {
    let mut paths = Vec::new();
    let mut pending_directories = vec![book.root.join(layout::REVIEW_DIR)];
    while let Some(directory) = pending_directories.pop() {
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                pending_directories.push(path);
                continue;
            }
            let relative = path.strip_prefix(&book.root).map_err(|_| {
                CoreError::InvalidBook(format!("review file outside the book: {}", path.display()))
            })?;
            let components: Option<Vec<&str>> = relative
                .components()
                .map(|component| component.as_os_str().to_str())
                .collect();
            let Some(components) = components else {
                return Err(CoreError::InvalidBook(format!(
                    "cannot exclude a non-UTF-8 review path from git: {}",
                    path.display()
                )));
            };
            paths.push(components.join("/"));
        }
    }
    Ok(paths)
}

/// Note files whose flags cannot be read: indexed ids that fail a full parse, and files whose
/// frontmatter id is unreadable. Either may be private, so they are withheld until they parse.
fn unparseable_note_paths(book: &Book, readable_notes: &[Note]) -> Vec<String> {
    let readable_ulids: HashSet<&str> = readable_notes.iter().map(|note| note.id.ulid()).collect();
    book.store
        .indexed_note_ids_including_unparseable()
        .iter()
        .filter(|id| !readable_ulids.contains(id.ulid()))
        .filter_map(|id| book.store.note_relative_path(id))
        .chain(book.store.unparseable_note_paths())
        .collect()
}

/// Commentary and world files that failed to parse: whether they belong to withheld content is
/// unknown, so they are excluded from git. They govern no other file, so excluding them is enough.
/// A skipped world's backdrop also stays withheld when a withheld note uses it (fails private).
fn unparseable_commentary_and_world_paths(book: &Book) -> Vec<String> {
    let skipped_paths = book.store.commentary_and_world_scan_issue_paths();
    if !skipped_paths.is_empty() {
        tracing::warn!(
            skipped_files = %crate::log_redaction::loggable(format!("{skipped_paths:?}")),
            "unparseable commentary/world files are excluded from git"
        );
    }
    skipped_paths
}

fn commentary_parent_is_withheld(child: &Note, withheld: &PublishWithheldSet) -> bool {
    child
        .commentary
        .as_ref()
        .is_some_and(|meta| withheld.note_ids.contains(&meta.parent_note_id))
}

/// Asset files (and their `.uuid` sidecars) that withheld notes or their commentary reference and
/// nothing public does. An asset shared with a public note stays committable: the public note
/// needs it, and the asset alone does not reveal the private text.
fn asset_paths_referenced_only_by_withheld(
    book: &Book,
    notes: &[Note],
    commentary: &[Note],
    worlds: &[World],
    withheld: &PublishWithheldSet,
) -> CoreResult<Vec<String>> {
    let mut withheld_refs = AssetReferences::default();
    let mut public_refs = AssetReferences::default();
    for note in notes.iter().chain(commentary) {
        let is_withheld = if note.object_type == ObjectType::Commentary {
            commentary_parent_is_withheld(note, withheld)
        } else {
            withheld.withholds_note(note)
        };
        let refs = if is_withheld {
            &mut withheld_refs
        } else {
            &mut public_refs
        };
        refs.add_note(note);
    }
    if withheld_refs.is_empty() {
        return Ok(Vec::new());
    }
    for world in worlds {
        public_refs.uuids.extend(world.backdrop.iter().cloned());
    }

    let registry = AssetRegistry::scan(&book.root)?;
    let public_files = public_refs.resolved_files(&registry);
    Ok(withheld_refs
        .resolved_files(&registry)
        .into_iter()
        .filter(|file| !public_files.contains(file))
        .flat_map(|file| {
            let sidecar = format!("{file}.uuid");
            let sidecar_exists = book.root.join(&sidecar).is_file();
            std::iter::once(file).chain(sidecar_exists.then_some(sidecar))
        })
        .collect())
}

#[derive(Default)]
struct AssetReferences {
    uuids: HashSet<String>,
    inline_paths: HashSet<String>,
}

impl AssetReferences {
    fn add_note(&mut self, note: &Note) {
        if let Some(asset) = &note.asset {
            self.uuids.insert(asset.uuid.clone());
        }
        // A locked note without recorded refs has unknown inline images; nothing to list for it.
        self.inline_paths
            .extend(inline_asset_references_of(note).unwrap_or_default());
    }

    fn is_empty(&self) -> bool {
        self.uuids.is_empty() && self.inline_paths.is_empty()
    }

    fn resolved_files(&self, registry: &AssetRegistry) -> BTreeSet<String> {
        self.uuids
            .iter()
            .filter_map(|uuid| registry.resolve(uuid).map(str::to_string))
            .chain(self.inline_paths.iter().cloned())
            .collect()
    }
}

/// Read `.gitignore` strictly and rewrite only its managed block. Only a missing file counts as
/// empty: an unreadable or non-UTF-8 file, or one with an unterminated managed block, is refused
/// so the user's own rules are never overwritten.
fn write_managed_gitignore_block(book: &Book, excluded_paths: &[String]) -> CoreResult<()> {
    let gitignore_path = book.root.join(GITIGNORE_FILE);
    let existing = match std::fs::read(&gitignore_path) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| {
            CoreError::InvalidBook(format!(
                "{} is not valid UTF-8; refusing to rewrite it. Fix its encoding, then retry.",
                gitignore_path.display()
            ))
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    let updated = publish::apply_managed_gitignore(&existing, excluded_paths).map_err(|_| {
        CoreError::InvalidBook(format!(
            "{} has a '{}' line without a matching '{}' line; refusing to rewrite it. Add the end \
             marker (or delete the start marker) by hand, then retry.",
            gitignore_path.display(),
            publish::GITIGNORE_BLOCK_START,
            publish::GITIGNORE_BLOCK_END
        ))
    })?;
    if updated != existing {
        write_atomic(&gitignore_path, updated.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "git_privacy_tests.rs"]
mod tests;
