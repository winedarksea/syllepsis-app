//! The schema-3 image section of an embedding sidecar: the vector of a Picture or Drawing note's
//! image, or the verdict that the image cannot be embedded. A verdict is stored, not retried,
//! until the image's bytes (or the settings that shape its input) change: its source hash covers
//! both, like every other part.
//!
//! Layout after the passage set: `0` (no image) or `1`, then the asset uuid (length-prefixed,
//! bounded), the 32-byte source hash, and an outcome tag — `0` with a `u32` dimension count and
//! that many `f32`s, or `1` with a length-prefixed, bounded reason.

use std::io::{Cursor, Read};

use crate::embeddings::sidecar::{ensure_remaining, read_u32, sidecar_parse_error};
use crate::embeddings::Embedding;
use crate::error::CoreResult;

/// Asset uuids are ulids or uuids; anything longer is a corrupt length field.
const MAX_ASSET_UUID_BYTES: usize = 64;
/// Reasons are short diagnostics; longer ones are cut (at a character boundary) when stored.
const MAX_UNEMBEDDABLE_REASON_BYTES: usize = 1024;
const OUTCOME_VECTOR: u8 = 0;
const OUTCOME_UNEMBEDDABLE: u8 = 1;
const ABSENT: u8 = 0;
const PRESENT: u8 = 1;

#[derive(Debug, Clone, PartialEq)]
pub enum StoredImageOutcome {
    Vector(Embedding),
    /// The image's bytes cannot be embedded (undecodable, too large, degenerate size).
    Unembeddable(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredImageEmbedding {
    /// The tracked asset the image came from (informational: freshness is by content hash).
    pub asset_uuid: String,
    pub source_hash: [u8; 32],
    pub outcome: StoredImageOutcome,
}

impl StoredImageEmbedding {
    pub fn vector(asset_uuid: &str, source_hash: [u8; 32], mut vector: Embedding) -> Self {
        vector.normalize();
        StoredImageEmbedding {
            asset_uuid: asset_uuid.to_string(),
            source_hash,
            outcome: StoredImageOutcome::Vector(vector),
        }
    }

    pub fn unembeddable(asset_uuid: &str, source_hash: [u8; 32], reason: &str) -> Self {
        let mut end = reason.len().min(MAX_UNEMBEDDABLE_REASON_BYTES);
        while !reason.is_char_boundary(end) {
            end -= 1;
        }
        StoredImageEmbedding {
            asset_uuid: asset_uuid.to_string(),
            source_hash,
            outcome: StoredImageOutcome::Unembeddable(reason[..end].to_string()),
        }
    }

    pub fn embedding(&self) -> Option<&Embedding> {
        match &self.outcome {
            StoredImageOutcome::Vector(vector) => Some(vector),
            StoredImageOutcome::Unembeddable(_) => None,
        }
    }
}

pub(super) fn validate_image_embedding(
    stored: &StoredImageEmbedding,
    dimensions: usize,
) -> CoreResult<()> {
    if stored.asset_uuid.len() > MAX_ASSET_UUID_BYTES {
        return Err(sidecar_parse_error("image asset uuid is too long"));
    }
    match &stored.outcome {
        StoredImageOutcome::Vector(vector) if vector.len() != dimensions => Err(
            sidecar_parse_error("image vector dimensions do not match model fingerprint"),
        ),
        StoredImageOutcome::Unembeddable(reason)
            if reason.len() > MAX_UNEMBEDDABLE_REASON_BYTES =>
        {
            Err(sidecar_parse_error("unembeddable reason is too long"))
        }
        _ => Ok(()),
    }
}

pub(super) fn write_image_embedding(out: &mut Vec<u8>, stored: Option<&StoredImageEmbedding>) {
    let Some(stored) = stored else {
        out.push(ABSENT);
        return;
    };
    out.push(PRESENT);
    write_short_string(out, &stored.asset_uuid);
    out.extend_from_slice(&stored.source_hash);
    match &stored.outcome {
        StoredImageOutcome::Vector(vector) => {
            out.push(OUTCOME_VECTOR);
            out.extend_from_slice(&(vector.len() as u32).to_le_bytes());
            for value in &vector.0 {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        StoredImageOutcome::Unembeddable(reason) => {
            out.push(OUTCOME_UNEMBEDDABLE);
            write_short_string(out, reason);
        }
    }
}

pub(super) fn read_image_embedding(
    cursor: &mut Cursor<&[u8]>,
    dimensions: usize,
) -> CoreResult<Option<StoredImageEmbedding>> {
    match read_u8(cursor)? {
        ABSENT => return Ok(None),
        PRESENT => {}
        _ => return Err(sidecar_parse_error("invalid image marker")),
    }
    let asset_uuid = read_bounded_string(cursor, MAX_ASSET_UUID_BYTES, "image asset uuid")?;
    let mut source_hash = [0u8; 32];
    cursor.read_exact(&mut source_hash)?;
    let outcome = match read_u8(cursor)? {
        OUTCOME_VECTOR => {
            let declared = read_u32(cursor)? as usize;
            if declared != dimensions {
                return Err(sidecar_parse_error(
                    "image vector has unexpected dimensions",
                ));
            }
            ensure_remaining(cursor, declared.saturating_mul(4), "image vector")?;
            let mut values = Vec::with_capacity(declared);
            for _ in 0..declared {
                let mut bytes = [0u8; 4];
                cursor.read_exact(&mut bytes)?;
                values.push(f32::from_le_bytes(bytes));
            }
            StoredImageOutcome::Vector(Embedding::new(values))
        }
        OUTCOME_UNEMBEDDABLE => StoredImageOutcome::Unembeddable(read_bounded_string(
            cursor,
            MAX_UNEMBEDDABLE_REASON_BYTES,
            "unembeddable reason",
        )?),
        _ => return Err(sidecar_parse_error("invalid image outcome tag")),
    };
    Ok(Some(StoredImageEmbedding {
        asset_uuid,
        source_hash,
        outcome,
    }))
}

/// Strings here are bounded well below `u32::MAX` by validation, so the length always fits.
fn write_short_string(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
}

fn read_bounded_string(cursor: &mut Cursor<&[u8]>, max: usize, what: &str) -> CoreResult<String> {
    let length = read_u32(cursor)? as usize;
    if length > max {
        return Err(sidecar_parse_error(format!(
            "{what} length {length} exceeds {max} bytes"
        )));
    }
    ensure_remaining(cursor, length, what)?;
    let mut bytes = vec![0u8; length];
    cursor.read_exact(&mut bytes)?;
    String::from_utf8(bytes).map_err(|error| sidecar_parse_error(error.to_string()))
}

fn read_u8(cursor: &mut Cursor<&[u8]>) -> CoreResult<u8> {
    let mut byte = [0u8; 1];
    cursor.read_exact(&mut byte)?;
    Ok(byte[0])
}
