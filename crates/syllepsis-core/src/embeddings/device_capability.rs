//! What this device's embedder may produce, and how its sessions are built.
//!
//! Device-local by design: it never changes the book's model fingerprint or any part's source
//! hash, so a vector a small phone writes is the one a laptop would write for the same input. A
//! small device instead *declines* parts that would cost too much memory (an image, a full-note
//! pass longer than it can afford) and leaves them to a bigger device; freshness then judges a
//! declined part as nothing this device can fix, so the worker does not requeue the note forever,
//! and sync ranking lets a bigger device's complete sidecar replace a partial one.

use crate::model::Note;
use crate::onnx::session_tuning::OnnxSessionTuning;

/// Tokens of a full-note pass that are not note text: the document template ("title: … | text:")
/// and the special tokens around it. Kept generous so the byte bound below stays a bound.
const FULL_NOTE_TEMPLATE_TOKEN_RESERVE: usize = 64;

/// Parts and session options for one device. The default (every part, ORT defaults) is a
/// desktop's, so nothing changes where no profile applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmbeddingDeviceCapability {
    pub session_tuning: OnnxSessionTuning,
    /// False: the vision encoder is never fetched or loaded, and image parts are left to another
    /// device.
    pub embed_images: bool,
    /// The longest full-note pass (tokens) this device runs; `None` means the book's budget,
    /// whatever it is. The pass is cut to the book's `max_document_tokens`, so a device whose
    /// limit covers that budget embeds every note; below it, only notes short enough to fit.
    pub full_note_max_tokens: Option<usize>,
}

impl Default for EmbeddingDeviceCapability {
    fn default() -> Self {
        EmbeddingDeviceCapability {
            session_tuning: OnnxSessionTuning::default(),
            embed_images: true,
            full_note_max_tokens: None,
        }
    }
}

impl EmbeddingDeviceCapability {
    /// Whether this device embeds `note`'s full-note vector under a book budget of
    /// `book_max_document_tokens`. A note too long for the device is judged by UTF-8 bytes, not
    /// tokens: the staleness sweep has no tokenizer, and a token never covers less than one
    /// byte, so a source within the byte limit is within the token limit too.
    pub fn produces_full_note_for(&self, note: &Note, book_max_document_tokens: usize) -> bool {
        let Some(device_max_tokens) = self.full_note_max_tokens else {
            return true;
        };
        if book_max_document_tokens <= device_max_tokens {
            return true;
        }
        let device_max_source_bytes =
            device_max_tokens.saturating_sub(FULL_NOTE_TEMPLATE_TOKEN_RESERVE);
        full_note_source_bytes(note) <= device_max_source_bytes
    }

    /// True when this device can produce every part of every note under this book budget.
    pub fn produces_every_part(&self, book_max_document_tokens: usize) -> bool {
        self.embed_images
            && self
                .full_note_max_tokens
                .is_none_or(|device_max| book_max_document_tokens <= device_max)
    }
}

/// Mirrors the input `EmbeddingProvider::embed_full_note` builds: the title plus the body, or the
/// summary when the body is blank.
fn full_note_source_bytes(note: &Note) -> usize {
    let content = if note.body.trim().is_empty() {
        &note.summary
    } else {
        &note.body
    };
    note.title.len() + content.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ObjectType;

    const BOOK_BUDGET: usize = 2_048;

    fn note_with(title: &str, summary: &str, body: &str) -> Note {
        let mut note = Note::new(ObjectType::Note, title, "syllepsis_001");
        note.summary = summary.into();
        note.body = body.into();
        note
    }

    fn limited_to(tokens: usize) -> EmbeddingDeviceCapability {
        EmbeddingDeviceCapability {
            full_note_max_tokens: Some(tokens),
            ..Default::default()
        }
    }

    #[test]
    fn default_capability_produces_every_part() {
        let capability = EmbeddingDeviceCapability::default();
        assert!(capability.produces_every_part(BOOK_BUDGET));
        let huge = note_with("t", "", &"x".repeat(1_000_000));
        assert!(capability.produces_full_note_for(&huge, BOOK_BUDGET));
    }

    #[test]
    fn a_device_covering_the_book_budget_embeds_every_full_note() {
        let capability = limited_to(BOOK_BUDGET);
        assert!(capability.produces_every_part(BOOK_BUDGET));
        let huge = note_with("t", "", &"x".repeat(1_000_000));
        assert!(capability.produces_full_note_for(&huge, BOOK_BUDGET));
    }

    #[test]
    fn below_the_book_budget_only_short_enough_notes_are_embedded() {
        let device_tokens = 1_024;
        let capability = limited_to(device_tokens);
        assert!(!capability.produces_every_part(BOOK_BUDGET));
        let byte_limit = device_tokens - FULL_NOTE_TEMPLATE_TOKEN_RESERVE;
        let fits = note_with("abcd", "", &"x".repeat(byte_limit - 4));
        let too_long = note_with("abcd", "", &"x".repeat(byte_limit - 3));
        assert!(capability.produces_full_note_for(&fits, BOOK_BUDGET));
        assert!(!capability.produces_full_note_for(&too_long, BOOK_BUDGET));
    }

    #[test]
    fn the_summary_stands_in_for_a_blank_body() {
        let capability = limited_to(128);
        let long_summary_blank_body = note_with("t", &"s".repeat(200), "   ");
        assert!(!capability.produces_full_note_for(&long_summary_blank_body, BOOK_BUDGET));
    }

    #[test]
    fn a_text_only_device_never_produces_every_part() {
        let capability = EmbeddingDeviceCapability {
            embed_images: false,
            ..Default::default()
        };
        assert!(!capability.produces_every_part(BOOK_BUDGET));
    }
}
