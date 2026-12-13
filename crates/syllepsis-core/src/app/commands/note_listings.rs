//! Light whole-book listings for UI that needs every note's identity but not its body: `@note`
//! autocomplete, the editor's position picker, and Prev/Next's book order. `list_notes` sends every body over IPC, which
//! cost seconds per note open on a low-end phone with a big book.

use serde::{Deserialize, Serialize};

use super::{book_view, NoteNeighborSummary};
use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::model::{ClassificationKind, Note, NoteVisibility, PriorEdge};
use crate::sort::RenderItem;
use crate::storage::{Book, NoteStore};

/// Body characters a list preview keeps: the Notebox and category cards show up to 200, plus the
/// untitled-note label's first line.
pub const LIST_BODY_PREVIEW_MAX_CHARS: usize = 240;

/// Longest `body_first_line` sent; the UI shows at most 80 characters of it.
pub const NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS: usize = 120;

/// One visible note's identity: what a title list, an `@note`/`waiting:` completion, or the
/// position picker's "after note" choices need. PIN-locked notes carry an empty summary and
/// body line (both are ciphertext on disk); the title is never encrypted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteTitleEntry {
    pub id: String,
    pub title: String,
    pub summary: String,
    /// The body's first non-blank line, for the UI's untitled-note fallback label.
    pub body_first_line: String,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub prior: Option<PriorEdge>,
    pub classification_kind: ClassificationKind,
    /// True for a PIN-locked note. Its title is plaintext, but a link written into another note
    /// (indexed, exported, published) must not carry it, so `@note` labels it neutrally.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub pin_locked: bool,
}

impl NoteTitleEntry {
    fn from_note(note: &Note) -> Self {
        let pin_locked = note.is_pin_locked();
        let body_first_line = if pin_locked {
            String::new()
        } else {
            note.body
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or_default()
                .chars()
                .take(NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS)
                .collect()
        };
        NoteTitleEntry {
            id: note.id.to_string(),
            title: note.title.clone(),
            summary: if pin_locked {
                String::new()
            } else {
                note.summary.clone()
            },
            body_first_line,
            prior: note.prior.clone(),
            classification_kind: note.metadata.classification.kind,
            pin_locked,
        }
    }
}

/// The notes `list_notes` returns for the active view, in the same title order, without bodies.
pub fn list_note_titles(book: &Book) -> CoreResult<Vec<NoteTitleEntry>> {
    let category_privacy = category_privacy_flags(book)?;
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| category_privacy.note_matches_visibility(note, NoteVisibility::Active))
        .collect();
    notes.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(notes.iter().map(NoteTitleEntry::from_note).collect())
}

/// The book's notes in Book View order, as Prev/Next needs them: id, title, and the summary's
/// first line (blank for a PIN-locked note). The frontend caches this and finds neighbours
/// itself, instead of running the whole `book_view` on every note switch as `note_neighbors` did.
pub fn book_order(book: &Book) -> CoreResult<Vec<NoteNeighborSummary>> {
    Ok(book_view(book)?
        .into_iter()
        .filter_map(|item| match item {
            RenderItem::Note(note) => Some(NoteNeighborSummary {
                id: note.id.to_string(),
                title: note.title,
                // Render items already blank a PIN-locked note's summary.
                summary: note
                    .summary
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS)
                    .collect(),
            }),
            RenderItem::Heading { .. } => None,
        })
        .collect())
}
