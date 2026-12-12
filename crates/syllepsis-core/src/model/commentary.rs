//! Typed metadata for commentary notes.
//!
//! Commentary is markdown-backed so it remains inspectable on disk, but it is a child object of a
//! parent note rather than part of the first-class note corpus. These fields give the app enough
//! structure to drive review, locking, and AI proposal workflows without parsing body markers.

use serde::{Deserialize, Serialize};

use crate::id::NoteId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum CommentaryKind {
    Proposal,
    FactCheck,
    Critique,
    Comment,
    Footnote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum CommentaryStatus {
    Locked,
    Open,
    Merged,
    Dismissed,
    Pinned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum CommentarySource {
    Ai,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum CommentaryTargetField {
    Body,
    Summary,
    Categories,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum FactCheckAssessment {
    StrongEvidence,
    SomeQuestionablePoints,
    ManyQuestionablePoints,
    FullFailure,
    NoCheckableClaims,
    ResponseFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CommentaryMetadata {
    pub parent_note_id: NoteId,
    pub kind: CommentaryKind,
    pub status: CommentaryStatus,
    pub source: CommentarySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_field: Option<CommentaryTargetField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_body_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_body: Option<String>,
    /// For a summary proposal: SHA-256 of the parent's summary it was generated against. Apply
    /// refuses (unless forced) when the live summary differs, so edits made since are not lost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_summary_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crdt_backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_crdt_snapshot_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact_check_passed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact_check_assessment: Option<FactCheckAssessment>,
    /// SHA-256 of the body text a fact-check judged (for a gate check, the proposal's body). A
    /// passing verdict approves a proposal only while its body still has this hash. Sealed with
    /// the other merge-base fields when the parent is PIN-locked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact_checked_text_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approves_commentary_id: Option<NoteId>,
    /// Why an AI result needs a human look before it is applied. Any warning keeps the result a
    /// proposal even when auto-accept is on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub review_warnings: Vec<CommentaryReviewWarning>,
}

/// A reason an AI proposal must be reviewed rather than applied automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum CommentaryReviewWarning {
    /// The model stopped at its output-token limit, so the text is incomplete.
    Truncated,
    /// The model returned nothing; applying it would blank the target field.
    EmptyReply,
    /// The note changed after the prompt was built (or the base is unknown).
    StaleBase,
    /// `%%comments%%` hidden from the model were appended to the end of the proposed body so
    /// applying it does not delete them; their original positions were lost.
    HiddenCommentsReattached,
    /// A Grammar or Rewrite reply changed `#tags`, `@refs`, `loc:` tokens, `||cloze||` spans or
    /// code that the prompt asked it to copy exactly.
    ProtectedMarkupChanged,
}

impl CommentaryMetadata {
    pub fn new(
        parent_note_id: NoteId,
        kind: CommentaryKind,
        source: CommentarySource,
    ) -> CommentaryMetadata {
        CommentaryMetadata {
            parent_note_id,
            kind,
            status: CommentaryStatus::Open,
            source,
            target_field: None,
            job_id: None,
            task: None,
            provider: None,
            model: None,
            base_body_sha256: None,
            base_body: None,
            base_summary_sha256: None,
            crdt_backend: None,
            base_crdt_snapshot_b64: None,
            fact_check_passed: None,
            fact_check_assessment: None,
            fact_checked_text_sha256: None,
            approves_commentary_id: None,
            review_warnings: Vec::new(),
        }
    }
}
