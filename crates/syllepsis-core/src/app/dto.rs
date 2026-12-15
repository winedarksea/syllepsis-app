//! Data-transfer objects for the application boundary (Tauri commands / future PWA worker).
//!
//! Why a separate type from [`Note`]: `Note`'s serde is tuned for *frontmatter* and skips the
//! `body` (the body lives below the frontmatter on disk). The API boundary must carry the
//! body, so [`NoteDto`] is the explicit over-the-wire shape. Keeping it distinct also means
//! the on-disk format and the API can evolve independently behind this seam.

use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::id::NoteId;
use crate::markdown::{checklist_summary, ChecklistSummary};
use crate::model::{
    AssetMetadata, CommentaryMetadata, EncryptionMeta, Metadata, Note, ObjectType, PriorEdge,
};

/// A note as sent to / received from the UI. Unlike [`Note`], this includes the body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteDto {
    pub id: String,
    #[serde(rename = "type")]
    pub object_type: ObjectType,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub categories: Vec<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub prior: Option<PriorEdge>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub location: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub asset: Option<AssetMetadata>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub commentary: Option<CommentaryMetadata>,
    /// Convenience flag for the UI (mirrors `prior.is_some()`).
    pub sorted: bool,
    pub metadata: Metadata,
    /// The body the editor last loaded, sent back alongside an edit so `update_note` can tell a
    /// normal save from a stale one (the note changed on disk since the editor opened it) and
    /// fold the save through the CRDT layer instead of blindly overwriting. `None` for callers
    /// that don't track a baseline (older clients, plugin writes) — those keep the legacy
    /// overwrite behavior untouched.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub baseline_body: Option<String>,
    /// True when the note is PIN-locked (`encryption.is_some()` on the stored [`Note`]).
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub pin_locked: bool,
    /// True when `summary`/`body` above are real plaintext rather than the locked placeholder.
    /// Only ever set by [`NoteDto::from_decrypted`] — never by [`NoteDto::from_note`], which is
    /// the fail-safe default every other core read path uses.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub unlocked: bool,
    /// True when the decrypted `body` above came from an older plaintext copy because the stored
    /// ciphertext could not be read (only the tauri `present()` boundary sets it). The UI must
    /// tell the user to check the note: saving it re-encrypts this possibly stale body.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub body_recovered_from_stale_copy: bool,
    /// The note's categories whose `hide_tagged_notes` hides it (for the "Hidden by category X"
    /// badge). Filled only by the read paths that show notes to the UI
    /// ([`Self::with_hidden_by_categories`]); empty from [`Self::from_note`]. Display-only: the
    /// view gates themselves come from `CategoryPrivacyFlags`, never from this field.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub hidden_by_categories: Vec<String>,
    /// True when `body` holds only the start of the note (list views' card preview, see
    /// [`Self::into_body_preview`]). Such a DTO must never be saved: [`Self::into_note`] refuses it,
    /// so a list item passed to a save by mistake can't truncate the note on disk.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub body_is_preview: bool,
    /// The whole body's checklist, sent only with a list preview ([`Self::into_body_preview`]),
    /// whose cut `body` cannot establish progress. `None` without a checklist, and always for a
    /// PIN-locked note, unlocked session or not: a list must not show what is inside one.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub checklist: Option<ChecklistSummary>,
    /// Internal-only channel between the tauri boundary and [`into_note`](Self::into_note):
    /// when re-encrypting a locked note's edit via `pinlock::encrypt_for_save`, the resulting
    /// [`EncryptionMeta`] is stashed here before calling this crate's `update_note`. Never
    /// serialized in either direction — a DTO arriving from the wire can never carry (or forge)
    /// encryption metadata this way.
    #[serde(skip)]
    pub encryption: Option<EncryptionMeta>,
}

impl NoteDto {
    /// Project a stored note into its API shape. **Fail-safe at the core**: whenever the note is
    /// PIN-locked, `summary`/`body` are blanked here regardless of caller — core can never leak
    /// locked content through any DTO path. The only way a DTO carries real plaintext for a locked
    /// note is [`NoteDto::from_decrypted`], called explicitly at the tauri boundary once a session
    /// key is available.
    pub fn from_note(note: &Note) -> NoteDto {
        let pin_locked = note.is_pin_locked();
        let mut metadata = metadata_without_unknown_keys(&note.metadata);
        if pin_locked {
            // Its counts describe the sealed checklist. A save keeps the stored record anyway.
            metadata.handoff = Default::default();
        }
        NoteDto {
            id: note.id.to_string(),
            object_type: note.object_type,
            title: note.title.clone(),
            summary: if pin_locked {
                String::new()
            } else {
                note.summary.clone()
            },
            body: if pin_locked {
                String::new()
            } else {
                note.body.clone()
            },
            categories: note.categories.clone(),
            prior: note.prior.clone(),
            location: note.location.clone(),
            asset: note.asset.clone(),
            commentary: note.commentary.clone(),
            sorted: note.is_sorted(),
            metadata,
            baseline_body: None,
            pin_locked,
            unlocked: false,
            body_recovered_from_stale_copy: false,
            hidden_by_categories: Vec::new(),
            body_is_preview: false,
            checklist: None,
            encryption: note.encryption.clone(),
        }
    }

    /// This DTO with `body` cut to its first `max_chars` characters and marked as a preview. List
    /// views show only a short slice of each body, and sending every full body over IPC made the
    /// Notebox and category lists slow on a low-end phone with a big book.
    pub fn into_body_preview(mut self, max_chars: usize) -> NoteDto {
        self.checklist = if self.pin_locked {
            None
        } else {
            checklist_summary(&self.body)
        };
        if let Some((cut_at, _)) = self.body.char_indices().nth(max_chars) {
            self.body.truncate(cut_at);
        }
        self.body_is_preview = true;
        self
    }

    /// [`Self::from_note`] plus the names of the categories that hide the note.
    pub fn with_hidden_by_categories(
        note: &Note,
        category_privacy: &crate::search::CategoryPrivacyFlags,
    ) -> NoteDto {
        let mut dto = NoteDto::from_note(note);
        dto.hidden_by_categories = category_privacy.categories_hiding_note(note);
        dto
    }

    /// Like [`Self::from_note`] but with `summary`/`body` already decrypted by the caller (the
    /// tauri boundary's `present()` helper, once a session key is available). Core itself never
    /// calls this — it is the one sanctioned bypass of the blanking above.
    pub fn from_decrypted(note: &Note, summary: String, body: String) -> NoteDto {
        let mut dto = NoteDto::from_note(note);
        dto.summary = summary;
        dto.body = body;
        dto.metadata = metadata_without_unknown_keys(&note.metadata);
        dto.unlocked = true;
        dto
    }

    /// Rebuild a stored note from an incoming DTO, stamping the book's dialect version.
    ///
    /// Unknown frontmatter keys never travel through the DTO, so the rebuilt note carries none;
    /// a caller overwriting an existing note must copy them from the stored copy (`update_note`
    /// does). Any stray keys the client put in `metadata` are dropped rather than persisted.
    pub fn into_note(self, dialect_version: impl Into<String>) -> CoreResult<Note> {
        if self.body_is_preview {
            return Err(crate::error::CoreError::InvalidBook(format!(
                "refusing to save note {} from a list preview: its body is truncated",
                self.id
            )));
        }
        Ok(Note {
            id: NoteId::parse(&self.id)?,
            object_type: self.object_type,
            markdown_version: dialect_version.into(),
            title: self.title,
            summary: self.summary,
            body: self.body,
            categories: self.categories,
            prior: self.prior,
            location: self.location,
            asset: self.asset,
            commentary: self.commentary,
            encryption: self.encryption,
            metadata: metadata_without_unknown_keys(&self.metadata),
            extra: Default::default(),
        })
    }
}

/// Unknown `metadata:` keys are backend-owned: keeping them off the API boundary means the client
/// can neither drop nor forge them, and arbitrary YAML (e.g. non-string map keys) can never make a
/// note fail to serialize as JSON.
fn metadata_without_unknown_keys(metadata: &Metadata) -> Metadata {
    metadata.without_unknown_keys()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dto_round_trips_through_a_note_with_body() {
        let mut note = Note::new(ObjectType::Note, "t", "syllepsis_001");
        note.body = "body that frontmatter serde would drop".into();
        let dto = NoteDto::from_note(&note);
        assert_eq!(dto.body, note.body);

        // The DTO serializes *with* the body (unlike the frontmatter form).
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains("body that frontmatter serde would drop"));

        let back = dto.into_note("syllepsis_001").unwrap();
        assert_eq!(back.id, note.id);
        assert_eq!(back.body, note.body);
    }

    #[test]
    fn list_preview_carries_progress_from_the_whole_body_but_not_for_a_locked_note() {
        let mut note = Note::new(ObjectType::Note, "Trials", "syllepsis_001");
        note.body = "- [x] one\n- [x] two\n- [ ] three\n- [ ] four\n".into();
        assert_eq!(NoteDto::from_note(&note).checklist, None);

        let preview = NoteDto::from_note(&note).into_body_preview(12);
        assert_eq!(preview.body, "- [x] one\n- ");
        let checklist = preview.checklist.unwrap();
        assert_eq!((checklist.done, checklist.total), (2, 4));
        assert_eq!(checklist.next_open_item.as_deref(), Some("three"));

        let mut unlocked = NoteDto::from_decrypted(&note, String::new(), note.body.clone());
        unlocked.pin_locked = true;
        assert_eq!(unlocked.into_body_preview(12).checklist, None);
    }
}
