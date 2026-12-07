//! Keeping synced pack manifests (`_packs/`) from carrying what a lock or git withholding hides.
//!
//! A manifest baseline holds two things per note: the change-detection hash (SHA-256, not
//! reversible) and a base-64 CRDT snapshot of the imported body (plaintext). Since `_packs/`
//! syncs, the snapshot of a PIN-locked note would publish the very text the lock seals, so the
//! lock scrubs it from every manifest and every sync conflict copy, and deletes this device's
//! unreadable-manifest backups that name the note. Membership and the hash stay, so the note is
//! still recognized as a pack member (a locked note is never auto-updated anyway).

use std::path::Path;

use crate::app::pack_manifest::BookPackManifest;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::storage::{layout, write_atomic, Book};

/// One `*.json` file under `_packs/`: a pack's manifest or a sync conflict copy of one.
pub struct PackManifestFile {
    /// Book-relative POSIX path, e.g. `_packs/garden-pack.json`.
    pub relative_path: String,
    /// The parsed manifest, `None` if the file does not parse.
    pub manifest: Option<BookPackManifest>,
    pub bytes: Vec<u8>,
}

/// Every `*.json` file under `_packs/` (manifests and conflict copies alike), sorted by path.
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
        if !name.ends_with(".json") || !entry.file_type()?.is_file() {
            continue;
        }
        let bytes = std::fs::read(entry.path())?;
        files.push(PackManifestFile {
            relative_path: format!("{}/{name}", layout::PACKS_DIR),
            manifest: serde_json::from_slice(&bytes).ok(),
            bytes,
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
        backup = %backup.display(),
        "pack manifest cannot be read; backing it up before the import replaces it"
    );
    write_atomic(&backup, bytes)
}

/// The PIN-lock scrub for `note`: drop its CRDT snapshot from every manifest and conflict copy
/// under `_packs/`, and delete this device's unreadable-manifest backups that name it.
///
/// Refuses (nothing locked yet; the lock is retryable) when a `_packs/` file that names the note
/// cannot be parsed: it may hold the note's text, and destroying a synced file is not this
/// step's call. Runs before the lock's commit point, so a later lock failure costs only the
/// snapshot (Merge is no longer offered for the note), never privacy.
pub fn scrub_pack_history_for_pin_lock(book_root: &Path, note: &NoteId) -> CoreResult<()> {
    let note_key = note.as_str();
    for file in read_pack_manifest_files(book_root)? {
        let Some(mut manifest) = file.manifest else {
            if mentions_note(&file.bytes, note) {
                return Err(CoreError::PinLock(format!(
                    "pack manifest {} cannot be read and may hold a copy of this note; repair or \
                     remove it, then lock the note again",
                    file.relative_path
                )));
            }
            continue;
        };
        let Some(baseline) = manifest.notes.get_mut(note_key) else {
            continue;
        };
        baseline.base_crdt_snapshot_b64.clear();
        // Rewriting from the struct also drops fields this version does not know, which could
        // carry text too; skip the write only when nothing would change.
        let scrubbed = serde_json::to_string_pretty(&manifest)?;
        if scrubbed.as_bytes() != file.bytes.as_slice() {
            write_atomic(&book_root.join(&file.relative_path), scrubbed.as_bytes())?;
        }
    }
    delete_unreadable_backups_naming(book_root, note)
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

/// Clear the snapshot of every note in `manifest` that is PIN-locked here (or cannot be read, so
/// may be). Covers a baseline this device captured before another device's lock synced in: the
/// lock scrubbed the locking device's manifests, not this in-memory one about to be saved.
pub(crate) fn drop_snapshots_of_pin_locked_notes(book: &Book, manifest: &mut BookPackManifest) {
    for (raw_id, baseline) in manifest.notes.iter_mut() {
        if baseline.base_crdt_snapshot_b64.is_empty() {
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
            baseline.base_crdt_snapshot_b64.clear();
        }
    }
}

/// Manifest files under `_packs/` git must withhold: those naming any note in `withheld_note_ids`,
/// and those that cannot be parsed (their privacy is unknown).
pub(crate) fn pack_manifest_paths_naming_withheld_notes(
    book_root: &Path,
    withheld_note_ids: &std::collections::HashSet<&str>,
) -> CoreResult<Vec<String>> {
    Ok(read_pack_manifest_files(book_root)?
        .into_iter()
        .filter(|file| match &file.manifest {
            None => true,
            Some(manifest) => manifest
                .notes
                .keys()
                .any(|id| withheld_note_ids.contains(id.as_str())),
        })
        .map(|file| file.relative_path)
        .collect())
}
