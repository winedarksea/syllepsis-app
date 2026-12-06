//! Whole-note revisions: how a PIN-locked note travels through managed cloud.
//!
//! A locked note's body is ciphertext whose nonces live in frontmatter, so it cannot ride the Loro
//! patch log (which carries only bodies, and a character merge of two ciphertexts is garbage).
//! Instead the note's stored file, byte for byte as on disk, is uploaded as an immutable object:
//!
//! `syllepsis-sync/books/{book}/notes/{ulid}/whole/{nanos}_{actor}_{lock}_{sha256}_{parent}.md`
//!
//! - Immutable, never overwritten: two devices uploading at once both land, so a race can never
//!   silently replace one device's version with the other's (object stores have no compare-and-swap).
//! - `nanos` is zero-padded, so the greatest path is the newest revision: the "head".
//! - `lock` (`locked`/`plain`) lets a device decide whether the exchange applies without downloading.
//!   A `plain` revision is only ever written for an unlock, so other devices learn of it.
//! - `sha256` is the file's hash; `parent` is the hash of the revision the uploader started from
//!   (`root` for none). Parent links let a device tell "the head descends from what I last synced"
//!   (take it) from "the head was written concurrently" (a conflict), using names alone.

use std::collections::{BTreeMap, BTreeSet};

use chrono::Utc;

use super::ManagedObjectEntry;
use crate::crdt::ActorId;

/// Directory segment of whole-note revisions below `notes/{ulid}/`.
pub(super) const WHOLE_NOTE_DIR_SEGMENT: &str = "/whole/";
const LOCKED_MARKER: &str = "locked";
const PLAIN_MARKER: &str = "plain";
const NO_PARENT_MARKER: &str = "root";
const REVISION_EXTENSION: &str = ".md";
/// Width of the zero-padded nanosecond timestamp; keeps lexicographic order equal to time order.
const TIMESTAMP_DIGITS: usize = 20;

/// One whole-note revision object, as described by its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct WholeNoteRevision {
    pub(super) path: String,
    pub(super) file_sha256: String,
    pub(super) parent_sha256: Option<String>,
    pub(super) pin_locked: bool,
    /// Object size from the listing. Lets the uploader notice a truncated head (an interrupted
    /// put on a provider without atomic writes) without downloading it.
    pub(super) size: u64,
}

/// Every revision of one note, oldest first.
#[derive(Debug, Clone, Default)]
pub(super) struct WholeNoteHistory {
    revisions: Vec<WholeNoteRevision>,
}

impl WholeNoteHistory {
    pub(super) fn push(&mut self, revision: WholeNoteRevision) {
        self.revisions.push(revision);
        self.revisions.sort_by(|a, b| a.path.cmp(&b.path));
    }

    pub(super) fn head(&self) -> Option<&WholeNoteRevision> {
        self.revisions.last()
    }

    pub(super) fn contains_file(&self, file_sha256: &str) -> bool {
        self.revisions.iter().any(|r| r.file_sha256 == file_sha256)
    }

    /// True if `ancestor_sha256` is reachable from `descendant_sha256` through parent links (or is
    /// the same file).
    pub(super) fn descends_from(&self, descendant_sha256: &str, ancestor_sha256: &str) -> bool {
        let mut pending = vec![descendant_sha256.to_string()];
        let mut visited = BTreeSet::new();
        while let Some(sha) = pending.pop() {
            if sha == ancestor_sha256 {
                return true;
            }
            if !visited.insert(sha.clone()) {
                continue;
            }
            pending.extend(
                self.revisions
                    .iter()
                    .filter(|r| r.file_sha256 == sha)
                    .filter_map(|r| r.parent_sha256.clone()),
            );
        }
        false
    }
}

/// Group a recursive listing of `notes_prefix` (`.../notes/`) into per-ulid histories. Objects
/// that are not whole-note revisions (patches, snapshots) or whose name does not parse are ignored.
pub(super) fn group_whole_note_revisions(
    notes_prefix: &str,
    entries: impl IntoIterator<Item = ManagedObjectEntry>,
) -> BTreeMap<String, WholeNoteHistory> {
    let mut histories: BTreeMap<String, WholeNoteHistory> = BTreeMap::new();
    for ManagedObjectEntry { path, size } in entries {
        let Some(relative) = path.strip_prefix(notes_prefix) else {
            continue;
        };
        let Some((ulid, name)) = relative.split_once(WHOLE_NOTE_DIR_SEGMENT) else {
            continue;
        };
        let Some(revision) = parse_revision_name(&path, name, size) else {
            continue;
        };
        histories
            .entry(ulid.to_string())
            .or_default()
            .push(revision);
    }
    histories
}

fn parse_revision_name(path: &str, name: &str, size: u64) -> Option<WholeNoteRevision> {
    let stem = name.strip_suffix(REVISION_EXTENSION)?;
    // From the right: the actor id may in principle contain `_`, the fixed fields cannot.
    let mut fields = stem.rsplitn(4, '_');
    let parent = fields.next()?;
    let file_sha256 = fields.next()?;
    let lock = fields.next()?;
    let timestamp_and_actor = fields.next()?;
    let (timestamp, _actor) = timestamp_and_actor.split_once('_')?;
    if timestamp.len() != TIMESTAMP_DIGITS || !timestamp.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pin_locked = match lock {
        LOCKED_MARKER => true,
        PLAIN_MARKER => false,
        _ => return None,
    };
    Some(WholeNoteRevision {
        path: path.to_string(),
        file_sha256: file_sha256.to_string(),
        parent_sha256: (parent != NO_PARENT_MARKER).then(|| parent.to_string()),
        pin_locked,
        size,
    })
}

/// Path for a new revision of note `ulid`.
pub(super) fn whole_note_revision_path(
    book_id: &str,
    ulid: &str,
    actor: &ActorId,
    pin_locked: bool,
    file_sha256: &str,
    parent_sha256: Option<&str>,
) -> String {
    format!(
        "syllepsis-sync/books/{book_id}/notes/{ulid}{WHOLE_NOTE_DIR_SEGMENT}{:0width$}_{}_{}_{file_sha256}_{}{REVISION_EXTENSION}",
        Utc::now().timestamp_nanos_opt().unwrap_or_default(),
        actor.as_str(),
        if pin_locked { LOCKED_MARKER } else { PLAIN_MARKER },
        parent_sha256.unwrap_or(NO_PARENT_MARKER),
        width = TIMESTAMP_DIGITS,
    )
}

/// The local file's side of the exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LocalWholeNote {
    pub(super) file_sha256: String,
    pub(super) pin_locked: bool,
}

/// What the whole-note exchange does for one note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WholeNoteDecision {
    /// Neither side is locked: the Loro patch log owns this note.
    NotEngaged,
    /// Local file equals the head.
    InSync,
    /// Upload the local file as a new revision on top of `parent_sha256`.
    UploadLocal { parent_sha256: Option<String> },
    /// The local file is what was last synced and the head descends from it: take the head.
    AdoptHead,
    /// Both sides changed (or their relation is unknown): see `resolve_whole_note_conflict`.
    Conflict,
}

/// Three-way decision between the local file, the remote head, and the base (the file hash this
/// device last synced). Without a recorded base, the local file is its own base exactly when it is
/// one of the cloud revisions (e.g. the state cache was lost); otherwise their relation is unknown,
/// which is a conflict, so neither side can be lost.
pub(super) fn decide_whole_note_exchange(
    local: Option<&LocalWholeNote>,
    history: Option<&WholeNoteHistory>,
    recorded_base_sha256: Option<&str>,
) -> WholeNoteDecision {
    let head = history.and_then(WholeNoteHistory::head);
    let (local, head) = match (local, head) {
        (None, Some(head)) if head.pin_locked => return WholeNoteDecision::AdoptHead,
        (None, _) => return WholeNoteDecision::NotEngaged,
        (Some(local), None) if local.pin_locked => {
            return WholeNoteDecision::UploadLocal {
                parent_sha256: None,
            }
        }
        (Some(_), None) => return WholeNoteDecision::NotEngaged,
        (Some(local), Some(head)) => (local, head),
    };
    if !local.pin_locked && !head.pin_locked {
        return WholeNoteDecision::NotEngaged;
    }
    if local.file_sha256 == head.file_sha256 {
        return WholeNoteDecision::InSync;
    }
    let history = history.expect("a head implies a history");
    let base = recorded_base_sha256.map(str::to_string).or_else(|| {
        history
            .contains_file(&local.file_sha256)
            .then(|| local.file_sha256.clone())
    });
    let Some(base) = base else {
        return WholeNoteDecision::Conflict;
    };
    let local_unchanged = base == local.file_sha256;
    if local_unchanged && history.descends_from(&head.file_sha256, &base) {
        return WholeNoteDecision::AdoptHead;
    }
    if !local_unchanged && head.file_sha256 == base {
        return WholeNoteDecision::UploadLocal {
            parent_sha256: Some(head.file_sha256.clone()),
        };
    }
    WholeNoteDecision::Conflict
}

#[cfg(test)]
#[path = "managed_whole_note_revisions_tests.rs"]
mod tests;
