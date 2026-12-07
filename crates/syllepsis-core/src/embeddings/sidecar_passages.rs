//! The passage section of a v2 embedding sidecar: per-paragraph int8 vectors with the body
//! ranges they describe.
//!
//! Wire layout, after the full-note vector: a presence byte; then the 32-byte `body_hash`, a
//! `u32` passage count, and per passage `byte_start: u32`, `byte_end: u32`, a 32-byte
//! `text_hash`, `scale: f32`, a `u32` length (which must equal the model dimensions) and that
//! many `i8` values. Decoding bounds the count before allocating and checks every range is
//! non-empty and after the previous one. Ranges index the note body the `body_hash` was taken
//! from, so a consumer may slice the body only while that hash still matches.

use std::io::{Cursor, Read};

use sha2::{Digest, Sha256};

use crate::config::{PassageConfig, MAX_STORED_PASSAGES_PER_NOTE};
use crate::embeddings::quantized::QuantizedEmbedding;
use crate::embeddings::sidecar::{ensure_remaining, read_u32, sidecar_parse_error};
use crate::error::CoreResult;

/// Bytes a passage occupies besides its vector values: two offsets, the text hash, the scale and
/// the vector length.
const PASSAGE_FIXED_BYTES: usize = 4 + 4 + 32 + 4 + 4;

#[derive(Debug, Clone, PartialEq)]
pub struct StoredPassage {
    pub byte_start: u32,
    pub byte_end: u32,
    /// [`passage_text_hash`] of the embedded (comment-free) passage text, so an unchanged
    /// paragraph keeps its vector across edits elsewhere in the note.
    pub text_hash: [u8; 32],
    pub vector: QuantizedEmbedding,
}

/// The passages of one note body. Always written by the v2 generator, even when the body yields
/// fewer than two passages (then `passages` is empty), so "segmented at this body" is a plain
/// hash comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredPassageSet {
    /// [`passage_body_hash`] of the body and segmentation limits the passages came from.
    pub body_hash: [u8; 32],
    pub passages: Vec<StoredPassage>,
}

/// Hash of the body plus the segmentation limits: changing a limit re-segments the note.
pub fn passage_body_hash(body: &str, cfg: &PassageConfig) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update((body.len() as u64).to_le_bytes());
    hasher.update(body.as_bytes());
    for limit in [
        cfg.min_passage_words,
        cfg.max_passage_words,
        cfg.max_passages_per_note,
    ] {
        hasher.update((limit as u64).to_le_bytes());
    }
    hasher.finalize().into()
}

/// Domain tag so a passage hash can never equal any other hash the book stores.
const PASSAGE_TEXT_HASH_DOMAIN: &[u8] = b"syllepsis-passage-text-v1";

/// SHA-256 over a domain tag, the book id and the passage text (length-prefixed).
///
/// Keyed by the book id, not a secret: the id is synced in `_book.md`, so every device derives
/// the same hash and passage reuse keeps working across devices. That stops a precomputed or
/// cross-book dictionary of paragraph hashes, but someone holding the whole book folder can still
/// test a guessed paragraph (as they can a guessed whole note against the full-note source hash,
/// and as they can simply read the Markdown). A real secret exists only once a PIN is set and
/// would orphan every hash when the PIN changes, so it is not used here.
pub fn passage_text_hash(book_id: &str, text: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(PASSAGE_TEXT_HASH_DOMAIN);
    for field in [book_id.as_bytes(), text.as_bytes()] {
        hasher.update((field.len() as u64).to_le_bytes());
        hasher.update(field);
    }
    hasher.finalize().into()
}

pub(super) fn validate_passage_set(set: &StoredPassageSet, dimensions: usize) -> CoreResult<()> {
    if set.passages.len() > MAX_STORED_PASSAGES_PER_NOTE {
        return Err(sidecar_parse_error(format!(
            "{} passages exceed the limit of {MAX_STORED_PASSAGES_PER_NOTE}",
            set.passages.len()
        )));
    }
    let mut previous_end = 0;
    for passage in &set.passages {
        if passage.byte_start >= passage.byte_end || passage.byte_start < previous_end {
            return Err(sidecar_parse_error(
                "passage ranges must be non-empty and in order",
            ));
        }
        previous_end = passage.byte_end;
        if passage.vector.len() != dimensions {
            return Err(sidecar_parse_error(
                "passage vector dimensions do not match model fingerprint",
            ));
        }
        if !passage.vector.scale.is_finite() || passage.vector.scale < 0.0 {
            return Err(sidecar_parse_error(
                "passage scale is not a finite non-negative number",
            ));
        }
    }
    Ok(())
}

pub(super) fn write_passage_set(out: &mut Vec<u8>, set: Option<&StoredPassageSet>) {
    let Some(set) = set else {
        out.push(0);
        return;
    };
    out.push(1);
    out.extend_from_slice(&set.body_hash);
    out.extend_from_slice(&(set.passages.len() as u32).to_le_bytes());
    for passage in &set.passages {
        out.extend_from_slice(&passage.byte_start.to_le_bytes());
        out.extend_from_slice(&passage.byte_end.to_le_bytes());
        out.extend_from_slice(&passage.text_hash);
        out.extend_from_slice(&passage.vector.scale.to_le_bytes());
        out.extend_from_slice(&(passage.vector.len() as u32).to_le_bytes());
        out.extend(passage.vector.values.iter().map(|value| *value as u8));
    }
}

pub(super) fn read_passage_set(
    cursor: &mut Cursor<&[u8]>,
    dimensions: usize,
) -> CoreResult<Option<StoredPassageSet>> {
    let mut present = [0u8; 1];
    cursor.read_exact(&mut present)?;
    match present[0] {
        0 => return Ok(None),
        1 => {}
        _ => return Err(sidecar_parse_error("invalid passage-set marker")),
    }
    let mut body_hash = [0u8; 32];
    cursor.read_exact(&mut body_hash)?;
    let count = read_u32(cursor)? as usize;
    if count > MAX_STORED_PASSAGES_PER_NOTE {
        return Err(sidecar_parse_error(format!(
            "declared {count} passages exceed the limit of {MAX_STORED_PASSAGES_PER_NOTE}"
        )));
    }
    let passage_bytes = PASSAGE_FIXED_BYTES.saturating_add(dimensions);
    ensure_remaining(cursor, count.saturating_mul(passage_bytes), "passage set")?;
    let mut passages = Vec::with_capacity(count);
    for _ in 0..count {
        let byte_start = read_u32(cursor)?;
        let byte_end = read_u32(cursor)?;
        let mut text_hash = [0u8; 32];
        cursor.read_exact(&mut text_hash)?;
        let mut scale_bytes = [0u8; 4];
        cursor.read_exact(&mut scale_bytes)?;
        let length = read_u32(cursor)? as usize;
        if length != dimensions {
            return Err(sidecar_parse_error(
                "stored passage vector has unexpected dimensions",
            ));
        }
        let mut raw = vec![0u8; length];
        cursor.read_exact(&mut raw)?;
        passages.push(StoredPassage {
            byte_start,
            byte_end,
            text_hash,
            vector: QuantizedEmbedding {
                scale: f32::from_le_bytes(scale_bytes),
                values: raw.into_iter().map(|byte| byte as i8).collect(),
            },
        });
    }
    let set = StoredPassageSet {
        body_hash,
        passages,
    };
    validate_passage_set(&set, dimensions)?;
    Ok(Some(set))
}
