//! Provenance a text-import commit stamps on its notes: the import batch on every note, and the
//! external source (with page range) when the user chose "Import as source".

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id::{is_valid_ulid, next_ulid};
use crate::model::{ImportBatchOrigin, NoteOrigin, SourceOrigin};

use super::TextImportPreviewItem;

/// Client-side provenance choices for one commit. Everything defaults so an older client (or a
/// request without it) still commits, as a new batch of the user's own notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportOriginRequest {
    /// Batch to file the notes under. A retry of a partial commit passes the id from the first
    /// report so the whole import stays one batch; `None` starts a new batch.
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub import_batch_id: Option<String>,
    /// Name shown for the batch in import review (usually the file name).
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub import_batch_label: Option<String>,
    /// "Import as source": every note is external material described by [`Self::source`].
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub import_as_source: bool,
    /// Required when [`Self::import_as_source`] is set; ignored otherwise.
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub source: Option<TextImportSourceDetails>,
}

/// The document being imported as a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextImportSourceDetails {
    /// Reuse an existing source id (a retry, or more of the same document); `None` mints one.
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub source_id: Option<String>,
    pub title: String,
    /// `model::SOURCE_KIND_*`, or any other short label.
    pub kind: String,
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub original_filename: Option<String>,
}

/// The validated batch and source for one commit, shared by every planned note.
pub(super) struct PlannedOrigin {
    batch: ImportBatchOrigin,
    source: Option<SourceOrigin>,
}

impl PlannedOrigin {
    /// Validate the request's provenance before any write. Client-supplied ids must be ulids so a
    /// crafted request cannot plant arbitrary text where the UI expects an identifier.
    pub(super) fn from_request(request: Option<&TextImportOriginRequest>) -> CoreResult<Self> {
        let default_request = TextImportOriginRequest::default();
        let request = request.unwrap_or(&default_request);
        let batch = ImportBatchOrigin {
            id: id_or_new(request.import_batch_id.as_deref(), "import batch id")?,
            label: request
                .import_batch_label
                .as_deref()
                .map(str::trim)
                .unwrap_or_default()
                .to_string(),
            imported_at: Some(Utc::now()),
            extra: Default::default(),
        };
        let source = if request.import_as_source {
            Some(planned_source(request.source.as_ref())?)
        } else {
            None
        };
        Ok(PlannedOrigin { batch, source })
    }

    pub(super) fn import_batch_id(&self) -> &str {
        &self.batch.id
    }

    pub(super) fn source_id(&self) -> Option<&str> {
        self.source.as_ref().map(|source| source.source_id.as_str())
    }

    /// The origin for one note; the source carries that item's own page range.
    pub(super) fn origin_for_item(&self, item: &TextImportPreviewItem) -> NoteOrigin {
        NoteOrigin {
            import_batch: Some(self.batch.clone()),
            source: self.source.as_ref().map(|source| SourceOrigin {
                page_start: item.page_start,
                page_end: item.page_end.or(item.page_start),
                ..source.clone()
            }),
            extra: Default::default(),
        }
    }
}

fn planned_source(details: Option<&TextImportSourceDetails>) -> CoreResult<SourceOrigin> {
    let details = details.ok_or_else(|| {
        CoreError::InvalidBook("import as source needs the source's title and kind".to_string())
    })?;
    let title = details.title.trim();
    if title.is_empty() {
        return Err(CoreError::InvalidBook(
            "import as source needs a source title".to_string(),
        ));
    }
    Ok(SourceOrigin {
        source_id: id_or_new(details.source_id.as_deref(), "source id")?,
        title: title.to_string(),
        kind: details.kind.trim().to_string(),
        original_filename: details
            .original_filename
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string),
        page_start: None,
        page_end: None,
        extra: Default::default(),
    })
}

fn id_or_new(supplied: Option<&str>, what: &str) -> CoreResult<String> {
    match supplied {
        None => Ok(next_ulid()),
        Some(id) if is_valid_ulid(id) => Ok(id.to_string()),
        Some(id) => Err(CoreError::InvalidBook(format!(
            "{what} \"{id}\" is not a valid id"
        ))),
    }
}
