//! [`SearchFilter`] — structured predicate sent from the UI to narrow search results.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::model::{ClassificationKind, NoteOrigin, NoteVisibility, ObjectType};

/// Structured search filter. All fields are optional/defaulted so an empty `SearchFilter` (i.e.
/// `SearchFilter::default()`) reproduces the existing unfiltered behavior — zero categories means
/// any category passes; zero object_types/classifications means any type/classification passes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchFilter {
    /// Which lifecycle bucket to search. Active is the default/RAG-safe corpus.
    pub visibility: NoteVisibility,
    /// Keep only notes in at least one of these categories (empty = any category).
    pub categories: Vec<String>,
    /// Keep only notes updated at or after this timestamp.
    pub updated_after: Option<DateTime<Utc>>,
    /// Keep only notes whose body is at least this many characters.
    pub min_body_len: Option<usize>,
    /// Keep only notes whose body is at most this many characters.
    pub max_body_len: Option<usize>,
    /// Keep only notes of these object types (empty = all types).
    pub object_types: Vec<ObjectType>,
    /// Keep only notes of these classifications (empty = all classifications).
    pub classifications: Vec<ClassificationKind>,
    /// When true, only starred notes pass.
    pub starred_only: bool,
    /// External sources versus the user's own writing (`metadata.origin.source`).
    pub provenance: NoteProvenanceFilter,
    /// Keep only notes taken from this source (`origin.source.source_id`); `None` = any.
    pub source_id: Option<String>,
}

/// Which side of the source / own-writing split a search covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum NoteProvenanceFilter {
    #[default]
    Any,
    /// Only notes imported as external material ("Import as source").
    Sources,
    /// Only the user's own notes: everything without a source.
    OwnNotes,
}

impl SearchFilter {
    /// The provenance half of the predicate. A pure filter on stored metadata, so it never
    /// changes how the notes that pass are ranked.
    pub fn passes_provenance(&self, origin: &NoteOrigin) -> bool {
        let source = origin.source.as_ref();
        let provenance_passes = match self.provenance {
            NoteProvenanceFilter::Any => true,
            NoteProvenanceFilter::Sources => source.is_some(),
            NoteProvenanceFilter::OwnNotes => source.is_none(),
        };
        let source_id_passes = match self.source_id.as_deref() {
            None => true,
            Some(wanted) => source.is_some_and(|source| source.source_id == wanted),
        };
        provenance_passes && source_id_passes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SourceOrigin;

    fn origin_from_source(source_id: &str) -> NoteOrigin {
        NoteOrigin {
            source: Some(SourceOrigin {
                source_id: source_id.into(),
                title: "Chen et al.".into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn provenance_filter_separates_sources_from_own_notes() {
        let own_note = NoteOrigin::default();
        let source_note = origin_from_source("01jf3k6w0000000000000000cd");
        let filter_for = |provenance| SearchFilter {
            provenance,
            ..Default::default()
        };

        let any = filter_for(NoteProvenanceFilter::Any);
        assert!(any.passes_provenance(&own_note) && any.passes_provenance(&source_note));
        let sources = filter_for(NoteProvenanceFilter::Sources);
        assert!(!sources.passes_provenance(&own_note) && sources.passes_provenance(&source_note));
        let own_notes = filter_for(NoteProvenanceFilter::OwnNotes);
        assert!(
            own_notes.passes_provenance(&own_note) && !own_notes.passes_provenance(&source_note)
        );
    }

    #[test]
    fn source_id_filter_keeps_only_that_source() {
        let filter = SearchFilter {
            source_id: Some("01jf3k6w0000000000000000cd".into()),
            ..Default::default()
        };
        assert!(filter.passes_provenance(&origin_from_source("01jf3k6w0000000000000000cd")));
        assert!(!filter.passes_provenance(&origin_from_source("01jf3k6w0000000000000000ef")));
        assert!(!filter.passes_provenance(&NoteOrigin::default()));
    }

    #[test]
    fn a_filter_from_an_older_client_without_provenance_still_parses() {
        let filter: SearchFilter = serde_json::from_str(r#"{"visibility":"active"}"#).unwrap();
        assert_eq!(filter.provenance, NoteProvenanceFilter::Any);
        assert!(filter.source_id.is_none());
    }
}
