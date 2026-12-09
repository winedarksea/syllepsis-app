//! Dismissed duplicate pairs: one synced file per pair, `_review/duplicate_dismissals/
//! {lower ulid}_{higher ulid}.json`, holding both notes' content fingerprints. A pair stays out of
//! the queue only while both fingerprints still match, so editing either note brings it back.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::read_reviewable_pair_for_action;
use crate::app::commands::save_reconcile::sha256_hex_of_parts;
use crate::error::CoreResult;
use crate::model::Note;
use crate::storage::{layout, write_atomic, Book};

/// One note of a dismissed pair, as it was when the pair was dismissed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DismissedNoteFingerprint {
    pub note_ulid: String,
    /// [`dismissal_content_hash`] of the note at dismissal time.
    pub content_hash: String,
}

/// The contents of a dismissal file. `notes` is ordered by ulid, matching the file name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateDismissal {
    pub notes: [DismissedNoteFingerprint; 2],
    pub dismissed_at: DateTime<Utc>,
}

/// The text a reader compares when judging two notes duplicates: a change to any of it is a
/// reason to look at the pair again.
fn dismissal_content_hash(note: &Note) -> String {
    sha256_hex_of_parts(&[&note.title, &note.summary, &note.body])
}

fn fingerprint_of(note: &Note) -> DismissedNoteFingerprint {
    DismissedNoteFingerprint {
        note_ulid: note.id.ulid().to_string(),
        content_hash: dismissal_content_hash(note),
    }
}

/// Dismiss the pair: it leaves the queue until either note's text changes. Both notes must be in
/// the review queue's gate (a gated note answers as not found). Dismissing again refreshes the
/// fingerprints.
pub fn dismiss_duplicate_pair(book: &Book, first_id: &str, second_id: &str) -> CoreResult<()> {
    dismiss_duplicate_pair_at(book, first_id, second_id, Utc::now())
}

pub(super) fn dismiss_duplicate_pair_at(
    book: &Book,
    first_id: &str,
    second_id: &str,
    now: DateTime<Utc>,
) -> CoreResult<()> {
    let (first, second) = read_reviewable_pair_for_action(book, first_id, second_id)?;
    let (lower, higher) = if first.id.ulid() <= second.id.ulid() {
        (&first, &second)
    } else {
        (&second, &first)
    };
    let dismissal = DuplicateDismissal {
        notes: [fingerprint_of(lower), fingerprint_of(higher)],
        dismissed_at: now,
    };
    write_atomic(
        &layout::duplicate_dismissal_path(&book.root, &first.id, &second.id),
        &serde_json::to_vec_pretty(&dismissal)?,
    )
}

/// Every readable dismissal, keyed by its (lower, higher) ulid pair. A file that does not parse is
/// skipped with a warning: the only effect is that its pair shows in the queue again, which the
/// user can dismiss anew (rewriting the file), whereas refusing the whole queue would hide every
/// other pair over one damaged synced file.
pub(super) fn read_all_dismissals(
    book: &Book,
) -> CoreResult<HashMap<(String, String), DuplicateDismissal>> {
    let directory = layout::duplicate_dismissals_dir(&book.root);
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(error.into()),
    };
    let mut dismissals = HashMap::new();
    for entry in entries {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some((lower_ulid, higher_ulid)) = file_name
            .to_str()
            .and_then(layout::duplicate_dismissal_ulids)
        else {
            continue;
        };
        let parsed = std::fs::read(entry.path())
            .map_err(crate::error::CoreError::from)
            .and_then(|bytes| Ok(serde_json::from_slice::<DuplicateDismissal>(&bytes)?));
        match parsed {
            Ok(dismissal) => {
                dismissals.insert((lower_ulid.to_string(), higher_ulid.to_string()), dismissal);
            }
            Err(error) => tracing::warn!(
                file = %crate::log_redaction::loggable_file_name(&entry.path()),
                error = %error,
                "ignoring an unreadable duplicate dismissal; its pair shows in the review queue"
            ),
        }
    }
    Ok(dismissals)
}

/// Whether the pair was dismissed and neither note's text changed since.
pub(super) fn pair_is_dismissed(
    dismissals: &HashMap<(String, String), DuplicateDismissal>,
    a_note: &Note,
    b_note: &Note,
) -> bool {
    let (lower, higher) = if a_note.id.ulid() <= b_note.id.ulid() {
        (a_note, b_note)
    } else {
        (b_note, a_note)
    };
    let key = (lower.id.ulid().to_string(), higher.id.ulid().to_string());
    dismissals
        .get(&key)
        .is_some_and(|dismissal| dismissal.notes == [fingerprint_of(lower), fingerprint_of(higher)])
}
