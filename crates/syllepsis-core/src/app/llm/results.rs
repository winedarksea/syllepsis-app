//! Storing a finished LLM result as a commentary proposal, and the optional `auto_accept` apply.
//!
//! The result is never written into the note here directly. It becomes a commentary child, and
//! applying goes through [`apply_commentary`] — the same path as a manual accept — so the
//! stale-base check, lifecycle locks, and fact-check gate hold for automatic applies too.
//! Anything that needs a human look (truncated, empty, stale, hidden comments moved) is recorded
//! as a [`CommentaryReviewWarning`] and keeps the result a proposal.

use crate::app::commentary::{
    apply_commentary, create_previous_version_commentary, create_proposal_commentary,
    ApplyCommentaryOptions,
};
use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::llm::{LlmTask, Proposal};
use crate::markdown::dialect::comment_spans;
use crate::model::{CommentaryReviewWarning, CommentaryStatus, LockMode, Note};
use crate::storage::{Book, NoteStore};

use super::{note_body_sha256_hex, refuse_pin_locked_note};

/// What happened to one finished LLM result.
#[derive(Debug, Clone)]
pub struct StoredLlmResult {
    /// The commentary proposal holding the result (already `Merged` when auto-applied).
    pub commentary: NoteDto,
    /// The updated target note when `auto_accept` applied the proposal.
    pub auto_applied_note: Option<NoteDto>,
}

/// Store `proposal` as a commentary child of its target note, then apply it at once when the
/// book's `auto_accept` is on and nothing needs review. `job_id` links the commentary to its
/// queued job; `approves_commentary_id` links a fact-check to the proposal it evaluates.
pub fn store_llm_result_as_commentary(
    book: &Book,
    proposal: &Proposal,
    job_id: Option<&str>,
    approves_commentary_id: Option<&NoteId>,
) -> CoreResult<StoredLlmResult> {
    if proposal.task == LlmTask::ImportSplit {
        return Err(CoreError::Llm(
            "import_split results are committed through the text import flow".to_string(),
        ));
    }
    let parent = book.store.read_note(&proposal.target)?;
    refuse_pin_locked_note(&parent)?;

    let (stored_proposal, warnings) = proposal_ready_for_review(proposal, &parent);
    let commentary_dto =
        create_proposal_commentary(book, &stored_proposal, job_id, approves_commentary_id)?;
    let commentary_id = NoteId::parse(&commentary_dto.id)?;
    let commentary_dto = if warnings.is_empty() {
        commentary_dto
    } else {
        record_review_warnings(book, &commentary_id, proposal, &warnings)?
    };

    let auto_applied_note =
        auto_accept_if_allowed(book, proposal, &parent, &commentary_dto, &warnings)?;
    Ok(StoredLlmResult {
        commentary: commentary_dto,
        auto_applied_note,
    })
}

/// The proposal as it should be stored, plus every reason it needs review.
fn proposal_ready_for_review(
    proposal: &Proposal,
    parent: &Note,
) -> (Proposal, Vec<CommentaryReviewWarning>) {
    let mut stored = proposal.clone();
    let mut warnings = Vec::new();
    if proposal.truncated {
        warnings.push(CommentaryReviewWarning::Truncated);
    }
    if proposal.content.trim().is_empty() {
        warnings.push(CommentaryReviewWarning::EmptyReply);
    }
    if is_applicable_proposal(proposal.task) && base_is_stale(proposal, parent) {
        warnings.push(CommentaryReviewWarning::StaleBase);
    }
    if proposal.task.replaces_body() {
        // Prompts never show `%%comments%%` to the model, so a body reply cannot contain them.
        // Appending the missing spans keeps them from being deleted on apply; their positions
        // are lost, hence the review warning.
        let missing: Vec<&str> = comment_spans(&parent.body)
            .into_iter()
            .filter(|span| !stored.content.contains(span))
            .collect();
        if !missing.is_empty() {
            let mut content = stored.content.trim_end().to_string();
            if !content.is_empty() {
                content.push_str("\n\n");
            }
            content.push_str(&missing.join("\n\n"));
            stored.content = content;
            warnings.push(CommentaryReviewWarning::HiddenCommentsReattached);
        }
    }
    (stored, warnings)
}

/// Tasks whose result changes a field of the note when applied (fact-check / devil's-advocate
/// results are annotations that are only read).
fn is_applicable_proposal(task: LlmTask) -> bool {
    matches!(
        task,
        LlmTask::Summarize
            | LlmTask::Grammar
            | LlmTask::Rewrite
            | LlmTask::GenerateFromSummary
            | LlmTask::CategorySuggest
    )
}

/// The note changed after the prompt was built. An unknown base counts as stale: it cannot be
/// shown to be safe to overwrite. A summary result replaces the summary, so an edit to the
/// summary while the model ran makes it stale as well as an edit to the body it summarizes.
fn base_is_stale(proposal: &Proposal, parent: &Note) -> bool {
    let body_is_stale =
        proposal.base_body_sha256.as_deref() != Some(note_body_sha256_hex(&parent.body).as_str());
    let summary_is_stale = proposal.task == LlmTask::Summarize
        && proposal.base_summary_sha256.as_deref()
            != Some(note_body_sha256_hex(&parent.summary).as_str());
    body_is_stale || summary_is_stale
}

/// Persist `warnings` on the stored commentary. For a stale body proposal the merge base that
/// commentary creation captured is the *current* body, which would make apply treat the result
/// as fresh (or CRDT-merge it as a replacement) and overwrite the edits made during generation.
/// So the base is reset to the generation-time hash and the current-body snapshot is dropped:
/// apply then refuses it as stale unless the user forces the replacement after review.
fn record_review_warnings(
    book: &Book,
    commentary_id: &NoteId,
    proposal: &Proposal,
    warnings: &[CommentaryReviewWarning],
) -> CoreResult<NoteDto> {
    let mut commentary = book.read_commentary_note(commentary_id)?;
    let metadata = commentary.commentary.as_mut().ok_or_else(|| {
        CoreError::InvalidBook("commentary note is missing commentary metadata".to_string())
    })?;
    metadata.review_warnings = warnings.to_vec();
    if proposal.task.replaces_body() && warnings.contains(&CommentaryReviewWarning::StaleBase) {
        metadata.base_body_sha256 = proposal.base_body_sha256.clone();
        metadata.base_body = None;
        metadata.crdt_backend = None;
        metadata.base_crdt_snapshot_b64 = None;
    }
    book.save_commentary_note(&commentary)?;
    Ok(NoteDto::from_note(&commentary))
}

/// Apply the stored proposal when `auto_accept` is on and it is safe to do without review. The
/// apply itself is [`apply_commentary`], so its own guards still run; a refusal there leaves the
/// result as a proposal rather than failing the job that produced it.
fn auto_accept_if_allowed(
    book: &Book,
    proposal: &Proposal,
    parent: &Note,
    commentary: &NoteDto,
    warnings: &[CommentaryReviewWarning],
) -> CoreResult<Option<NoteDto>> {
    if let Some(reason) = auto_accept_blocker(book, proposal, parent, commentary, warnings) {
        tracing::debug!(commentary = %commentary.id, reason, "llm: result kept as a proposal");
        return Ok(None);
    }
    // A replaced summary is kept by the apply itself (manual applies need it too).
    if proposal.task.replaces_body() && !parent.body.trim().is_empty() {
        create_previous_version_commentary(book, parent, &parent.body)?;
    }
    match apply_commentary(book, &commentary.id, ApplyCommentaryOptions::default()) {
        Ok(updated) => Ok(Some(updated)),
        Err(error) => {
            tracing::warn!(
                commentary = %commentary.id,
                error = %error,
                "llm: auto-accept refused; result kept as a proposal"
            );
            Ok(None)
        }
    }
}

fn auto_accept_blocker(
    book: &Book,
    proposal: &Proposal,
    parent: &Note,
    commentary: &NoteDto,
    warnings: &[CommentaryReviewWarning],
) -> Option<&'static str> {
    if !book.config.llm.auto_accept {
        return Some("auto_accept is off");
    }
    if !is_applicable_proposal(proposal.task) {
        return Some("annotation results are not applied");
    }
    if !warnings.is_empty() {
        return Some("result needs review");
    }
    if parent.metadata.lifecycle.lock != LockMode::None {
        return Some("note is lifecycle-locked");
    }
    let status = commentary.commentary.as_ref().map(|meta| meta.status);
    if status != Some(CommentaryStatus::Open) {
        return Some("proposal is not open");
    }
    None
}
