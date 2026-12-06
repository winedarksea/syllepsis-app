//! Conflict copies: the losing variant of a file changed on both sides, kept next to the winner.
//!
//! A note's copy must not reuse the note's id: storage refuses an id found in two files
//! (`storage/store_duplicates.rs`), so a same-id copy would make the live note unopenable. A plain
//! note's copy therefore gets a fresh id, fork-like: new ulid, a title marking it as a conflict
//! copy, lineage in `metadata.fork`, every other frontmatter field copied. The new ulid is derived
//! from the loser's content hash (not minted randomly) so two devices resolving the same conflict
//! write byte-identical copies at the same path and converge instead of conflicting again.
//!
//! Copies that cannot take a fresh id keep their bytes verbatim under a non-`.md` name, so the note
//! scan never indexes them: a PIN-locked loser (its ciphertext is bound to its ulid through the
//! AEAD associated data, so a new id would make it undecryptable — rename it back to `.md` once the
//! live note is gone to recover it) and an unparseable note whose frontmatter still names an id.

use std::path::Path;

use serde::Deserialize;
use ulid::Ulid;

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::frontmatter;
use crate::model::{ForkInfo, Note};
use crate::sync::local_folder::content_revision;

/// Appended to a conflict copy's title so the user can tell it from the live note.
const CONFLICT_COPY_TITLE_SUFFIX: &str = " (sync conflict copy)";

/// Appended to the name of a note copy that must stay out of the note scan (see module docs).
const UNINDEXED_NOTE_COPY_SUFFIX: &str = ".txt";

/// Hex digits of the loser's content hash that seed the copy ulid's 80 random bits.
const ULID_RANDOM_HEX_DIGITS: usize = 20;

/// Hex digits of the loser's content hash kept in the copy's file name.
const CONFLICT_PATH_HASH_HEX_DIGITS: usize = 8;

/// A conflict copy ready to write: where it goes (book-relative) and its bytes.
#[derive(Debug)]
pub(in crate::sync) struct ConflictCopy {
    pub(in crate::sync) relative_path: String,
    pub(in crate::sync) bytes: Vec<u8>,
}

/// The conflict copy for `loser_bytes`, the losing variant of the file at `path`.
pub(in crate::sync) fn conflict_copy_of_bytes(
    path: &str,
    marker: &str,
    loser_bytes: &[u8],
) -> CoreResult<ConflictCopy> {
    let loser_hash = content_revision(loser_bytes);
    let relative_path = conflict_path(path, marker, &loser_hash);
    let verbatim = |relative_path: String| ConflictCopy {
        relative_path,
        bytes: loser_bytes.to_vec(),
    };
    if !path.ends_with(".md") {
        return Ok(verbatim(relative_path));
    }
    let Ok(text) = std::str::from_utf8(loser_bytes) else {
        // The note scan cannot read a non-UTF-8 file's id, so it can never duplicate one.
        return Ok(verbatim(relative_path));
    };
    match frontmatter::parse_note(text) {
        Ok(note) if !note.is_pin_locked() => {
            conflict_copy_with_fresh_id(relative_path, &note, &loser_hash)
        }
        Ok(_) => Ok(verbatim(relative_path + UNINDEXED_NOTE_COPY_SUFFIX)),
        Err(_) if frontmatter_names_a_note_id(text) => {
            Ok(verbatim(relative_path + UNINDEXED_NOTE_COPY_SUFFIX))
        }
        Err(_) => Ok(verbatim(relative_path)),
    }
}

/// The conflict copy of `losing_note` (a plain note whose variant at `path` lost a merge).
pub(super) fn conflict_copy_of_note(
    path: &str,
    marker: &str,
    losing_note: &Note,
) -> CoreResult<ConflictCopy> {
    let loser_hash = content_revision(frontmatter::serialize_note(losing_note)?.as_bytes());
    conflict_copy_with_fresh_id(
        conflict_path(path, marker, &loser_hash),
        losing_note,
        &loser_hash,
    )
}

fn conflict_copy_with_fresh_id(
    relative_path: String,
    losing_note: &Note,
    loser_hash: &str,
) -> CoreResult<ConflictCopy> {
    let mut copy = losing_note.clone();
    copy.title = format!("{}{CONFLICT_COPY_TITLE_SUFFIX}", losing_note.title);
    copy.id = NoteId::with_ulid(
        losing_note.id.type_prefix(),
        &copy.title,
        &conflict_copy_ulid(&losing_note.id, loser_hash)?,
    );
    copy.metadata.fork = Some(ForkInfo {
        forked_from: losing_note.id.clone(),
        // The losing edit's own timestamp, not "now": both devices must serialize the same bytes.
        forked_at: losing_note.metadata.dates.updated,
        extra: Default::default(),
    });
    Ok(ConflictCopy {
        relative_path,
        bytes: frontmatter::serialize_note(&copy)?.into_bytes(),
    })
}

/// A ulid that is a pure function of the original note and the loser's content: the original's
/// timestamp (so the copy sorts next to it) and 80 random bits taken from the content hash.
fn conflict_copy_ulid(original: &NoteId, loser_hash: &str) -> CoreResult<String> {
    let original_ulid = Ulid::from_string(&original.ulid().to_uppercase())
        .map_err(|e| CoreError::Sync(format!("conflict copy of {original}: bad ulid: {e}")))?;
    let random_hex = loser_hash.get(..ULID_RANDOM_HEX_DIGITS).ok_or_else(|| {
        CoreError::Sync(format!("conflict copy of {original}: short content hash"))
    })?;
    let random = u128::from_str_radix(random_hex, 16)
        .map_err(|e| CoreError::Sync(format!("conflict copy of {original}: {e}")))?;
    // Note ids carry lowercase ulids (`id::is_valid_ulid`).
    Ok(Ulid::from_parts(original_ulid.timestamp_ms(), random)
        .to_string()
        .to_lowercase())
}

/// True if `text`'s frontmatter carries a note id — what the note scan keys files on, even when
/// the rest of the note fails to parse.
fn frontmatter_names_a_note_id(text: &str) -> bool {
    #[derive(Deserialize)]
    struct FrontmatterIdOnly {
        #[allow(dead_code)]
        id: NoteId,
    }
    frontmatter::split_frontmatter(text)
        .is_some_and(|(yaml, _body)| serde_yaml::from_str::<FrontmatterIdOnly>(&yaml).is_ok())
}

/// Build the conflict-copy path for `path`: `{stem}.{marker}-{hash8}.{ext}` next to the original.
/// The hash makes the name deterministic across devices, so both write the identical copy.
pub(in crate::sync) fn conflict_path(path: &str, marker: &str, loser_hash: &str) -> String {
    let short = &loser_hash[..loser_hash.len().min(CONFLICT_PATH_HASH_HEX_DIGITS)];
    let p = Path::new(path);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let name = match p.extension().and_then(|e| e.to_str()) {
        Some(ext) => format!("{stem}.{marker}-{short}.{ext}"),
        None => format!("{stem}.{marker}-{short}"),
    };
    match p
        .parent()
        .and_then(|parent| parent.to_str())
        .filter(|s| !s.is_empty())
    {
        Some(parent) => format!("{parent}/{name}"),
        None => name,
    }
}
