//! Versioned, synced embedding records for one note.
//!
//! The sidecar is deliberately independent of Markdown and SQLite. Markdown remains the user's
//! source document, while SQLite is a disposable local projection. The binary format keeps the
//! synced artifact compact and avoids YAML float churn.
//!
//! Schema 2 adds the per-paragraph passage set ([`super::sidecar_passages`]); schema 3 the image
//! vector of a Picture or Drawing note ([`super::sidecar_images`]). Schema 2 still decodes, with
//! no image: a text note's file stays fresh, and an image note's reads as missing its image, so
//! only image notes re-embed (their fresh text vectors are reused). Schema-1 files are
//! no longer decoded: they predate EmbeddingGemma 2, whose fingerprint makes every older file
//! incompatible anyway. Their decode error is recognizable ([`is_retired_schema_error`]) so
//! readers treat them as an expected re-embed, not as corrupt files to warn about.

use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::config::PassageConfig;
use crate::embeddings::freshness::{EmbeddingFreshnessContext, TextEmbeddingPolicy};
use crate::embeddings::image_source::NoteImageExpectation;
use crate::embeddings::sidecar_images::{
    read_image_embedding, validate_image_embedding, write_image_embedding, StoredImageEmbedding,
};
use crate::embeddings::sidecar_passages::{
    passage_body_hash, read_passage_set, validate_passage_set, write_passage_set, StoredPassageSet,
};
use crate::embeddings::Embedding;
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::storage::atomic::write_atomic;

const MAGIC: &[u8; 8] = b"SYLVEC01";
pub const SIDECAR_SCHEMA_VERSION: u32 = 3;
/// The oldest schema still decoded (it lacks the image section).
const OLDEST_DECODED_SCHEMA_VERSION: u32 = 2;
const SIDECAR_PARSE_CONTEXT: &str = "embedding sidecar";
const RETIRED_SCHEMA_MESSAGE_PREFIX: &str = "retired schema version";
pub const INPUT_POLICY_VERSION: &str = "embeddinggemma2-head-tail-v3-passages-images";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddingModelFingerprint {
    pub model_id: String,
    pub model_revision: String,
    pub quantization: String,
    pub dimensions: usize,
    pub input_policy_version: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredEmbedding {
    pub source_hash: [u8; 32],
    pub vector: Embedding,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NoteEmbeddingSidecar {
    pub note_ulid: String,
    pub generated_at_unix_ms: i64,
    pub model: EmbeddingModelFingerprint,
    pub summary: Option<StoredEmbedding>,
    pub full_note: Option<StoredEmbedding>,
    /// Per-paragraph vectors (schema 2). `None` only in test fixtures.
    pub passage_set: Option<StoredPassageSet>,
    /// The note's image vector or unembeddable verdict (schema 3); `None` for a note without an
    /// embeddable image, and for every schema-2 file.
    pub image: Option<StoredImageEmbedding>,
}

impl NoteEmbeddingSidecar {
    pub fn new(
        note: &Note,
        model: EmbeddingModelFingerprint,
        text_policy: &TextEmbeddingPolicy,
        summary: Option<Embedding>,
        full_note: Option<Embedding>,
    ) -> NoteEmbeddingSidecar {
        NoteEmbeddingSidecar {
            note_ulid: note.id.ulid().to_string(),
            generated_at_unix_ms: Utc::now().timestamp_millis(),
            model,
            summary: summary.map(|mut vector| {
                vector.normalize();
                StoredEmbedding {
                    source_hash: summary_source_hash(note),
                    vector,
                }
            }),
            full_note: full_note.map(|mut vector| {
                vector.normalize();
                StoredEmbedding {
                    source_hash: full_note_source_hash(note, text_policy.max_document_tokens),
                    vector,
                }
            }),
            passage_set: None,
            image: None,
        }
    }

    pub fn with_image(mut self, image: Option<StoredImageEmbedding>) -> NoteEmbeddingSidecar {
        self.image = image;
        self
    }

    pub fn with_passage_set(mut self, passage_set: StoredPassageSet) -> NoteEmbeddingSidecar {
        self.passage_set = Some(passage_set);
        self
    }

    /// A passage set exists and was segmented from the note's current body with these limits.
    pub fn passage_set_is_fresh(&self, note: &Note, cfg: &PassageConfig) -> bool {
        self.passage_set
            .as_ref()
            .is_some_and(|set| set.body_hash == passage_body_hash(&note.body, cfg))
    }

    /// Every stored part describes the note's current content: nothing for the worker to redo.
    pub fn is_fully_fresh(&self, note: &Note, context: &EmbeddingFreshnessContext) -> bool {
        self.summary_is_fresh(note)
            && self.full_note_is_fresh(note, &context.text)
            && self.passage_set_is_fresh(note, &context.text.passages)
            && self.image_is_fresh(&context.image_expectation(note))
    }

    /// Some part is stale and this device can redo it. A part the device declines (an image on
    /// a text-only device, a full note longer than it runs) is not work here: a bigger device
    /// fills it, and requeueing the note would only reload the model for nothing.
    pub fn has_work_for_device(&self, note: &Note, context: &EmbeddingFreshnessContext) -> bool {
        !self.summary_is_fresh(note)
            || !self.passage_set_is_fresh(note, &context.text.passages)
            || (!self.full_note_is_fresh(note, &context.text)
                && context.device_produces_full_note(note))
            || (!self.image_is_fresh(&context.image_expectation(note))
                && context.device.embed_images)
    }

    /// The stored image part matches what the note's image now is. An image whose bytes are not
    /// here yet cannot be judged: a stored part of the same asset is kept as fresh, one of another
    /// asset (the picture was replaced) is not.
    pub fn image_is_fresh(&self, expected: &NoteImageExpectation) -> bool {
        match expected {
            NoteImageExpectation::NotApplicable => self.image.is_none(),
            NoteImageExpectation::Unavailable { asset_uuid } => self
                .image
                .as_ref()
                .is_none_or(|stored| &stored.asset_uuid == asset_uuid),
            NoteImageExpectation::Available(source) => self
                .image
                .as_ref()
                .is_some_and(|stored| stored.source_hash == source.source_hash),
        }
    }

    pub fn is_compatible_with(&self, expected: &EmbeddingModelFingerprint) -> bool {
        &self.model == expected
    }

    pub fn summary_is_fresh(&self, note: &Note) -> bool {
        if note.summary.trim().is_empty() {
            return self.summary.is_none();
        }
        self.summary
            .as_ref()
            .is_some_and(|stored| stored.source_hash == summary_source_hash(note))
    }

    pub fn full_note_is_fresh(&self, note: &Note, text_policy: &TextEmbeddingPolicy) -> bool {
        let content_is_empty = note.body.trim().is_empty() && note.summary.trim().is_empty();
        if note.title.trim().is_empty() && content_is_empty {
            return self.full_note.is_none();
        }
        self.full_note.as_ref().is_some_and(|stored| {
            stored.source_hash == full_note_source_hash(note, text_policy.max_document_tokens)
        })
    }
}

pub fn summary_source_hash(note: &Note) -> [u8; 32] {
    hash_fields(&[note.title.as_bytes(), note.summary.as_bytes()])
}

/// The full-note vector's inputs: title, content, and the token budget its head and tail were cut
/// to, so a budget change re-embeds this vector (and only this one).
pub fn full_note_source_hash(note: &Note, max_document_tokens: usize) -> [u8; 32] {
    let content = if note.body.trim().is_empty() {
        note.summary.as_bytes()
    } else {
        note.body.as_bytes()
    };
    let budget = (max_document_tokens as u64).to_le_bytes();
    hash_fields(&[note.title.as_bytes(), content, &budget])
}

fn hash_fields(fields: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for field in fields {
        hasher.update((field.len() as u64).to_le_bytes());
        hasher.update(field);
    }
    hasher.finalize().into()
}

pub fn write_sidecar_atomic(path: &Path, sidecar: &NoteEmbeddingSidecar) -> CoreResult<()> {
    write_atomic(path, &encode(sidecar)?)
}

pub fn read_sidecar(path: &Path) -> CoreResult<NoteEmbeddingSidecar> {
    decode(&fs::read(path)?)
}

/// [`read_sidecar`] for a consumer that knows its model's dimensions: a header naming any other
/// dimension (a corrupt file, or one synced from a differently configured device) is rejected
/// before its vectors are read.
pub fn read_sidecar_for_model_dimensions(
    path: &Path,
    model_dimensions: usize,
) -> CoreResult<NoteEmbeddingSidecar> {
    decode_for_model_dimensions(&fs::read(path)?, model_dimensions)
}

pub fn encode(sidecar: &NoteEmbeddingSidecar) -> CoreResult<Vec<u8>> {
    validate_sidecar(sidecar)?;
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&SIDECAR_SCHEMA_VERSION.to_le_bytes());
    out.extend_from_slice(&sidecar.generated_at_unix_ms.to_le_bytes());
    write_string(&mut out, &sidecar.note_ulid)?;
    write_string(&mut out, &sidecar.model.model_id)?;
    write_string(&mut out, &sidecar.model.model_revision)?;
    write_string(&mut out, &sidecar.model.quantization)?;
    out.extend_from_slice(&(sidecar.model.dimensions as u32).to_le_bytes());
    write_string(&mut out, &sidecar.model.input_policy_version)?;
    write_stored_embedding(&mut out, sidecar.summary.as_ref())?;
    write_stored_embedding(&mut out, sidecar.full_note.as_ref())?;
    write_passage_set(&mut out, sidecar.passage_set.as_ref());
    write_image_embedding(&mut out, sidecar.image.as_ref());
    Ok(out)
}

/// Decode a sidecar of any dimension. Header lengths are still checked against the bytes present,
/// so a corrupt header cannot drive a large allocation.
pub fn decode(bytes: &[u8]) -> CoreResult<NoteEmbeddingSidecar> {
    decode_checked(bytes, None)
}

/// Decode a sidecar that must carry `model_dimensions`-wide vectors.
pub fn decode_for_model_dimensions(
    bytes: &[u8],
    model_dimensions: usize,
) -> CoreResult<NoteEmbeddingSidecar> {
    decode_checked(bytes, Some(model_dimensions))
}

fn decode_checked(
    bytes: &[u8],
    model_dimensions: Option<usize>,
) -> CoreResult<NoteEmbeddingSidecar> {
    let mut cursor = Cursor::new(bytes);
    let mut magic = [0u8; 8];
    cursor.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(CoreError::parse("embedding sidecar", "invalid magic"));
    }
    let version = read_u32(&mut cursor)?;
    if version < OLDEST_DECODED_SCHEMA_VERSION {
        return Err(CoreError::parse(
            SIDECAR_PARSE_CONTEXT,
            format!("{RETIRED_SCHEMA_MESSAGE_PREFIX} {version}"),
        ));
    }
    if version > SIDECAR_SCHEMA_VERSION {
        return Err(CoreError::parse(
            "embedding sidecar",
            format!("unsupported schema version {version}"),
        ));
    }
    let generated_at_unix_ms = read_i64(&mut cursor)?;
    let note_ulid = read_string(&mut cursor)?;
    let model_id = read_string(&mut cursor)?;
    let model_revision = read_string(&mut cursor)?;
    let quantization = read_string(&mut cursor)?;
    let dimensions = read_u32(&mut cursor)? as usize;
    if let Some(expected) = model_dimensions.filter(|expected| *expected != dimensions) {
        return Err(CoreError::parse(
            "embedding sidecar",
            format!(
                "header declares {dimensions} dimensions; the configured model uses {expected}"
            ),
        ));
    }
    let input_policy_version = read_string(&mut cursor)?;
    let summary = read_stored_embedding(&mut cursor, dimensions)?;
    let full_note = read_stored_embedding(&mut cursor, dimensions)?;
    let passage_set = read_passage_set(&mut cursor, dimensions)?;
    let image = if version >= SIDECAR_SCHEMA_VERSION {
        read_image_embedding(&mut cursor, dimensions)?
    } else {
        None
    };
    if cursor.position() != bytes.len() as u64 {
        return Err(CoreError::parse(
            "embedding sidecar",
            "unexpected trailing bytes",
        ));
    }
    let sidecar = NoteEmbeddingSidecar {
        note_ulid,
        generated_at_unix_ms,
        model: EmbeddingModelFingerprint {
            model_id,
            model_revision,
            quantization,
            dimensions,
            input_policy_version,
        },
        summary,
        full_note,
        passage_set,
        image,
    };
    validate_sidecar(&sidecar)?;
    Ok(sidecar)
}

fn validate_sidecar(sidecar: &NoteEmbeddingSidecar) -> CoreResult<()> {
    if sidecar.model.dimensions == 0 {
        return Err(CoreError::parse(
            "embedding sidecar",
            "zero vector dimensions",
        ));
    }
    for stored in [sidecar.summary.as_ref(), sidecar.full_note.as_ref()]
        .into_iter()
        .flatten()
    {
        if stored.vector.len() != sidecar.model.dimensions {
            return Err(CoreError::parse(
                "embedding sidecar",
                "vector dimensions do not match model fingerprint",
            ));
        }
    }
    if let Some(passage_set) = &sidecar.passage_set {
        validate_passage_set(passage_set, sidecar.model.dimensions)?;
    }
    if let Some(image) = &sidecar.image {
        validate_image_embedding(image, sidecar.model.dimensions)?;
    }
    Ok(())
}

fn write_stored_embedding(out: &mut Vec<u8>, stored: Option<&StoredEmbedding>) -> CoreResult<()> {
    match stored {
        None => out.push(0),
        Some(stored) => {
            out.push(1);
            out.extend_from_slice(&stored.source_hash);
            out.extend_from_slice(&(stored.vector.len() as u32).to_le_bytes());
            for value in &stored.vector.0 {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    Ok(())
}

fn read_stored_embedding(
    cursor: &mut Cursor<&[u8]>,
    expected_dimensions: usize,
) -> CoreResult<Option<StoredEmbedding>> {
    let mut present = [0u8; 1];
    cursor.read_exact(&mut present)?;
    if present[0] == 0 {
        return Ok(None);
    }
    if present[0] != 1 {
        return Err(CoreError::parse(
            "embedding sidecar",
            "invalid optional-vector marker",
        ));
    }
    let mut source_hash = [0u8; 32];
    cursor.read_exact(&mut source_hash)?;
    let dimensions = read_u32(cursor)? as usize;
    if dimensions != expected_dimensions {
        return Err(CoreError::parse(
            "embedding sidecar",
            "stored vector has unexpected dimensions",
        ));
    }
    ensure_remaining(cursor, dimensions.saturating_mul(4), "vector")?;
    let mut values = Vec::with_capacity(dimensions);
    for _ in 0..dimensions {
        let mut bytes = [0u8; 4];
        cursor.read_exact(&mut bytes)?;
        values.push(f32::from_le_bytes(bytes));
    }
    Ok(Some(StoredEmbedding {
        source_hash,
        vector: Embedding::new(values),
    }))
}

fn write_string(out: &mut Vec<u8>, value: &str) -> CoreResult<()> {
    let bytes = value.as_bytes();
    let length = u32::try_from(bytes.len())
        .map_err(|_| CoreError::Model("embedding sidecar string is too large".into()))?;
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_string(cursor: &mut Cursor<&[u8]>) -> CoreResult<String> {
    let length = read_u32(cursor)? as usize;
    ensure_remaining(cursor, length, "string")?;
    let mut bytes = vec![0u8; length];
    cursor.read_exact(&mut bytes)?;
    String::from_utf8(bytes)
        .map_err(|error| CoreError::parse("embedding sidecar", error.to_string()))
}

/// The error a sidecar from an older schema decodes to: stale by construction, not corrupt.
pub fn is_retired_schema_error(error: &CoreError) -> bool {
    matches!(error, CoreError::Parse { context, message }
        if context == SIDECAR_PARSE_CONTEXT && message.starts_with(RETIRED_SCHEMA_MESSAGE_PREFIX))
}

pub(super) fn sidecar_parse_error(message: impl Into<String>) -> CoreError {
    CoreError::parse("embedding sidecar", message.into())
}

/// Reject a declared length that exceeds the bytes left, before allocating for it.
pub(super) fn ensure_remaining(
    cursor: &Cursor<&[u8]>,
    needed: usize,
    what: &str,
) -> CoreResult<()> {
    let remaining = cursor
        .get_ref()
        .len()
        .saturating_sub(cursor.position() as usize);
    if needed > remaining {
        return Err(CoreError::parse(
            "embedding sidecar",
            format!(
                "declared {what} length {needed} bytes would exceed the {remaining} bytes left"
            ),
        ));
    }
    Ok(())
}

pub(super) fn read_u32(cursor: &mut Cursor<&[u8]>) -> CoreResult<u32> {
    let mut bytes = [0u8; 4];
    cursor.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_i64(cursor: &mut Cursor<&[u8]>) -> CoreResult<i64> {
    let mut bytes = [0u8; 8];
    cursor.read_exact(&mut bytes)?;
    Ok(i64::from_le_bytes(bytes))
}

#[cfg(test)]
#[path = "sidecar_tests_bounds.rs"]
mod bounds_tests;

#[cfg(test)]
#[path = "sidecar_tests_passages.rs"]
mod passage_tests;

#[cfg(test)]
#[path = "sidecar_tests_basic.rs"]
mod tests;
