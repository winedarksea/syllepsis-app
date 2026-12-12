//! Where a note came from: the import batch that created it and, for material the user imported
//! as an external source (a paper, a PDF), which source and pages.
//!
//! Separate from [`super::Authorship::ownership`], which names the *account* that owns a note
//! (a cloud identity handle the user reassigns); it cannot say "this text is someone else's
//! work" or point at a document and page.
//!
//! Every field defaults, so a hand-edited or partly written `origin:` section never makes the
//! whole note unreadable; the backend writes it (`app::text_import::commit`) and an editor save
//! keeps the stored value (`app::commands::note_save`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::is_default;

/// Source kinds the importer writes. Stored as a plain string, not an enum, so a kind written by
/// a newer build or a plugin still parses.
pub const SOURCE_KIND_PDF: &str = "pdf";
pub const SOURCE_KIND_TEXT: &str = "text";

/// Provenance of a note. Empty (and omitted from the frontmatter) for notes written by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteOrigin {
    /// The import run that created this note; every note of one import shares it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub import_batch: Option<ImportBatchOrigin>,
    /// Set when the note is external material, not the user's own writing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub source: Option<SourceOrigin>,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl NoteOrigin {
    pub fn is_empty(&self) -> bool {
        is_default(self)
    }

    /// Every unknown-key map in this section, for the backend-owned strip/restore pair.
    pub(super) fn clear_unknown_keys(&mut self) {
        self.extra.clear();
        if let Some(batch) = self.import_batch.as_mut() {
            batch.extra.clear();
        }
        if let Some(source) = self.source.as_mut() {
            source.extra.clear();
        }
    }

    /// Put back `stored`'s unknown keys. A sub-section this copy no longer has takes its keys with
    /// it, matching how [`super::Metadata::restore_unknown_keys_from`] treats `fork`.
    pub(super) fn restore_unknown_keys_from(&mut self, stored: &NoteOrigin) {
        self.extra = stored.extra.clone();
        if let (Some(own), Some(stored)) = (self.import_batch.as_mut(), &stored.import_batch) {
            own.extra = stored.extra.clone();
        }
        if let (Some(own), Some(stored)) = (self.source.as_mut(), &stored.source) {
            own.extra = stored.extra.clone();
        }
    }
}

/// One import run. The id lets the UI list and resume "this import" across sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportBatchOrigin {
    pub id: String,
    /// What the user called the import (often the file name); empty when none was given.
    #[serde(skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub imported_at: Option<DateTime<Utc>>,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// The external document a note was taken from, and where in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SourceOrigin {
    /// Shared by every note from the same document, so "everything from this source" is one query.
    pub source_id: String,
    pub title: String,
    /// See [`SOURCE_KIND_PDF`] and friends; free-form so unknown kinds survive.
    #[serde(skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub original_filename: Option<String>,
    /// First and last page (1-based, inclusive) the note's text came from, when the importer knew.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub page_start: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub page_end: Option<u32>,
    /// Keys this build does not know (see [`super::Metadata::extra`]).
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[cfg(test)]
mod tests {
    use super::super::Metadata;
    use super::*;

    fn sample_origin() -> NoteOrigin {
        NoteOrigin {
            import_batch: Some(ImportBatchOrigin {
                id: "01jf3k6w0000000000000000ab".into(),
                label: "Chen 2024.pdf".into(),
                imported_at: Some(Utc::now()),
                extra: BTreeMap::new(),
            }),
            source: Some(SourceOrigin {
                source_id: "01jf3k6w0000000000000000cd".into(),
                title: "Chen et al.".into(),
                kind: SOURCE_KIND_PDF.into(),
                original_filename: Some("chen-2024.pdf".into()),
                page_start: Some(12),
                page_end: Some(13),
                extra: BTreeMap::new(),
            }),
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn empty_origin_is_omitted_from_metadata_yaml() {
        let yaml = serde_yaml::to_string(&Metadata::now()).unwrap();
        assert!(!yaml.contains("origin"), "{yaml}");
    }

    #[test]
    fn origin_with_batch_and_source_round_trips() {
        let mut meta = Metadata::now();
        meta.origin = sample_origin();
        let yaml = serde_yaml::to_string(&meta).unwrap();
        assert!(yaml.contains("origin:"));
        assert!(yaml.contains("page_start: 12"));
        let back: Metadata = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(back, meta);
    }

    #[test]
    fn a_partial_hand_edited_origin_still_parses() {
        let origin: NoteOrigin =
            serde_yaml::from_str("source:\n  title: Notes from a talk\nimport_batch: {}\n")
                .unwrap();
        let source = origin.source.unwrap();
        assert_eq!(source.title, "Notes from a talk");
        assert!(source.source_id.is_empty());
        assert_eq!(source.page_start, None);
        assert!(origin.import_batch.unwrap().imported_at.is_none());
    }
}
