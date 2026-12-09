//! Keeping synced pack manifests (`_packs/`) from carrying what a lock or git withholding hides.
//!
//! A manifest baseline holds two private things per note: a base-64 CRDT snapshot of the
//! imported body (plaintext) and the change-detection hash (an unsalted SHA-256 of title,
//! summary, categories and body, so it confirms a guessed text). Since `_packs/` syncs, both are
//! cleared for a PIN-locked note in every manifest and every sync conflict copy, and this
//! device's unreadable-manifest backups that name the note are deleted. Membership stays, so the
//! note is still recognized as a pack member; without the hash it is never auto-updated (see
//! `app::pack::classify`), even once unlocked again.
//!
//! The lock scrubs its own device; [`scrub_pack_history_of_pin_locked_notes`] runs after every
//! sync pass that brought in a manifest or a note, for a manifest synced back by a device that
//! imported before the lock reached it.

use std::path::{Path, PathBuf};

use crate::app::pack_manifest::{BookPackManifest, NoteBaseline};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::storage::{layout, write_atomic, Book};
use crate::sync::SyncReport;

/// What could be read of one `*.json` file under `_packs/`.
pub enum PackManifestFileContents {
    Parsed(BookPackManifest),
    /// Read, but not a manifest (truncated, hand-edited, a newer incompatible format).
    Unparseable(Vec<u8>),
    /// Not readable at all (permissions, a cloud placeholder that will not download): its
    /// privacy is unknown, so it is treated at least as cautiously as an unparseable one.
    Unreadable(std::io::Error),
}

/// One `*.json` file under `_packs/`: a pack's manifest or a sync conflict copy of one.
pub struct PackManifestFile {
    /// Book-relative POSIX path, e.g. `_packs/garden-pack.json`.
    pub relative_path: String,
    pub absolute_path: PathBuf,
    pub contents: PackManifestFileContents,
}

/// Every `*.json` file under `_packs/` (manifests and conflict copies alike), sorted by path. A
/// file that cannot be read is reported as [`PackManifestFileContents::Unreadable`], never an
/// error, so one bad file cannot block a git publish or a lock's clear refusal.
pub fn read_pack_manifest_files(book_root: &Path) -> CoreResult<Vec<PackManifestFile>> {
    let packs_dir = layout::packs_dir(book_root);
    let entries = match std::fs::read_dir(&packs_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".json") {
            continue;
        }
        let contents = match entry.file_type() {
            Ok(file_type) if !file_type.is_file() => continue,
            Ok(_) => match std::fs::read(entry.path()) {
                Ok(bytes) => match serde_json::from_slice(&bytes) {
                    Ok(manifest) => PackManifestFileContents::Parsed(manifest),
                    Err(_) => PackManifestFileContents::Unparseable(bytes),
                },
                Err(error) => PackManifestFileContents::Unreadable(error),
            },
            Err(error) => PackManifestFileContents::Unreadable(error),
        };
        files.push(PackManifestFile {
            relative_path: format!("{}/{name}", layout::PACKS_DIR),
            absolute_path: entry.path(),
            contents,
        });
    }
    files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(files)
}

/// Copy `bytes` (a file at `_packs/{pack_id}.json` that is not a readable manifest for that pack)
/// to `_sync/unreadable/_packs/{pack_id}-{ulid}.json` before it is overwritten. `_sync/` is never
/// synced (`sync::is_local_only`) and is git-ignored, so the backup stays on this device.
pub(crate) fn back_up_unreadable_pack_manifest(
    book_root: &Path,
    pack_id: &str,
    bytes: &[u8],
) -> CoreResult<()> {
    let backup = layout::unreadable_pack_manifest_backup_dir(book_root)
        .join(format!("{pack_id}-{}.json", ulid::Ulid::new()));
    tracing::warn!(
        pack = pack_id,
        backup = %crate::log_redaction::loggable_file_name(&backup),
        "pack manifest cannot be read; backing it up before the import replaces it"
    );
    write_atomic(&backup, bytes)
}

/// The PIN-lock scrub for `note`: clear its snapshot and hash in every manifest and conflict copy
/// under `_packs/`, and delete this device's unreadable-manifest backups that name it.
///
/// Refuses before writing anything (nothing locked yet; the lock is retryable) when a `_packs/`
/// file is unreadable, or unparseable and names the note: it may hold the note's text, and
/// destroying a synced file is not this step's call. Runs before the lock's commit point, so a
/// later lock failure costs only the baseline (no Update or Merge for the note), never privacy.
pub fn scrub_pack_history_for_pin_lock(book_root: &Path, note: &NoteId) -> CoreResult<()> {
    let files = read_pack_manifest_files(book_root)?;
    for file in &files {
        match &file.contents {
            PackManifestFileContents::Unreadable(error) => {
                return Err(pin_lock_refusal(file, &format!("cannot be read ({error})")));
            }
            PackManifestFileContents::Unparseable(bytes) if mentions_note(bytes, note) => {
                return Err(pin_lock_refusal(file, "cannot be parsed"));
            }
            _ => {}
        }
    }
    for file in files {
        let PackManifestFileContents::Parsed(mut manifest) = file.contents else {
            continue;
        };
        let Some(baseline) = manifest.notes.get_mut(note.as_str()) else {
            continue;
        };
        if clear_private_baseline_fields(baseline) {
            write_scrubbed_manifest(&file.absolute_path, &manifest)?;
        }
    }
    delete_unreadable_backups_naming(book_root, note)
}

fn pin_lock_refusal(file: &PackManifestFile, problem: &str) -> CoreError {
    let path = file.absolute_path.display();
    CoreError::PinLock(format!(
        "the note was not locked: pack manifest {path} {problem} and may hold a copy of this \
         note. Repair the file, or delete it, then lock the note again. Deleting it also deletes \
         it on your other synced devices and drops the pack baselines it records, so that pack's \
         notes will need an explicit choice (default Skip) on their next re-import. The {} \
         folder is hidden in the app; open it in the notebook folder on disk.",
        layout::PACKS_DIR
    ))
}

/// Clear the snapshot and hash of every note in every parsed `_packs/` manifest and conflict
/// copy that is PIN-locked here (or cannot be read, so may be). Runs after a sync pass that
/// brought in a manifest or a note ([`sync_pass_may_need_pack_scrub`]): a device that imported
/// before a lock reached it syncs back a manifest still holding the locked note's baseline.
///
/// Files that cannot be read or parsed are left alone (git withholds them; a lock refuses over
/// them): there is nothing field-level to scrub, and a synced file is not this step's to delete.
pub fn scrub_pack_history_of_pin_locked_notes(book: &Book) -> CoreResult<()> {
    for file in read_pack_manifest_files(&book.root)? {
        match file.contents {
            PackManifestFileContents::Parsed(mut manifest) => {
                if clear_private_baseline_fields_of_pin_locked_notes(book, &mut manifest) {
                    write_scrubbed_manifest(&file.absolute_path, &manifest)?;
                }
            }
            PackManifestFileContents::Unparseable(_) | PackManifestFileContents::Unreadable(_) => {
                tracing::warn!(
                    path = %file.relative_path,
                    "pack manifest cannot be read; not scrubbed of PIN-locked notes"
                );
            }
        }
    }
    Ok(())
}

/// Whether `report`'s pass may have brought in a baseline of a PIN-locked note: it pulled,
/// merged or conflicted a `_packs/` file, or a note (whose lock may just have arrived).
pub fn sync_pass_may_need_pack_scrub(report: &SyncReport) -> bool {
    let packs_prefix = format!("{}/", layout::PACKS_DIR);
    report
        .pulled
        .iter()
        .chain(&report.merged)
        .chain(&report.conflicted)
        .any(|path| path.starts_with(&packs_prefix) || crate::sync::is_note_md(path))
}

/// Unknown fields survive the rewrite (a newer version's data is not this one's to drop).
fn write_scrubbed_manifest(path: &Path, manifest: &BookPackManifest) -> CoreResult<()> {
    write_atomic(path, serde_json::to_string_pretty(manifest)?.as_bytes())
}

/// Clear what a baseline holds of the note's text; true if anything changed.
fn clear_private_baseline_fields(baseline: &mut NoteBaseline) -> bool {
    let had_private_fields = !baseline.base_crdt_snapshot_b64.is_empty()
        || !baseline.base_tracked_content_sha256.is_empty();
    baseline.base_crdt_snapshot_b64.clear();
    baseline.base_tracked_content_sha256.clear();
    had_private_fields
}

/// Unreadable backups cannot be scrubbed field by field; one that names the note is deleted. It
/// only ever held pack bookkeeping (a re-import rebuilds a baseline), never a note.
fn delete_unreadable_backups_naming(book_root: &Path, note: &NoteId) -> CoreResult<()> {
    let backup_dir = layout::unreadable_pack_manifest_backup_dir(book_root);
    let entries = match std::fs::read_dir(&backup_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let path = entry?.path();
        if path.is_file() && mentions_note(&std::fs::read(&path)?, note) {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Whether raw (possibly corrupt) manifest bytes mention `note`, by its ulid (manifests key notes
/// by full id, which contains it).
fn mentions_note(bytes: &[u8], note: &NoteId) -> bool {
    let ulid = note.ulid().to_ascii_lowercase();
    String::from_utf8_lossy(bytes)
        .to_ascii_lowercase()
        .contains(&ulid)
}

/// Clear the snapshot and hash of every note in `manifest` that is PIN-locked here (or cannot be
/// read, so may be); true if anything changed. Also run on the in-memory manifest an import is
/// about to save, which may hold a baseline captured before another device's lock synced in.
pub(crate) fn clear_private_baseline_fields_of_pin_locked_notes(
    book: &Book,
    manifest: &mut BookPackManifest,
) -> bool {
    let mut changed = false;
    for (raw_id, baseline) in manifest.notes.iter_mut() {
        if baseline.base_crdt_snapshot_b64.is_empty()
            && baseline.base_tracked_content_sha256.is_empty()
        {
            continue;
        }
        let possibly_locked = match NoteId::parse(raw_id) {
            Ok(id) => match book.store.read_note_if_exists(&id) {
                Ok(note) => note.is_some_and(|note| note.is_pin_locked()),
                Err(_) => true,
            },
            Err(_) => false,
        };
        if possibly_locked {
            changed |= clear_private_baseline_fields(baseline);
        }
    }
    changed
}

/// Manifest files under `_packs/` git must withhold: those naming any note in `withheld_note_ids`,
/// and those that cannot be read or parsed (their privacy is unknown).
pub(crate) fn pack_manifest_paths_naming_withheld_notes(
    book_root: &Path,
    withheld_note_ids: &std::collections::HashSet<&str>,
) -> CoreResult<Vec<String>> {
    Ok(read_pack_manifest_files(book_root)?
        .into_iter()
        .filter(|file| match &file.contents {
            PackManifestFileContents::Parsed(manifest) => manifest
                .notes
                .keys()
                .any(|id| withheld_note_ids.contains(id.as_str())),
            PackManifestFileContents::Unparseable(_) | PackManifestFileContents::Unreadable(_) => {
                true
            }
        })
        .map(|file| file.relative_path)
        .collect())
}
