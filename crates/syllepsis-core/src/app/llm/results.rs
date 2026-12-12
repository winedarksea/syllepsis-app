//! Storing a finished LLM result as a commentary proposal, and the optional `auto_accept` apply.
//!
//! The result is never written into the note here directly. It becomes a commentary child, and
//! applying goes through [`apply_commentary`] — the same path as a manual accept — so the
//! stale-base check, lifecycle locks, and fact-check gate hold for automatic applies too.
//! Anything that needs a human look (truncated, empty, stale, hidden comments moved, protected
//! markup changed) is recorded
//! as a [`CommentaryReviewWarning`] and keeps the result a proposal.
//!
//! A PIN-locked target (decision 6) needs the session key: the review checks run against the
//! decrypted note, the commentary is sealed before its only write, and it is never auto-applied.

use crate::app::commentary::sealed::{readable_parent, save_new_commentary_sealed_when};
use crate::app::commentary::{apply_commentary, build_proposal_commentary, ApplyCommentaryOptions};
use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::llm::reply_fences::unwrap_whole_reply_fence;
use crate::llm::{LlmTask, Proposal};
use crate::markdown::dialect::{comment_spans, strip_comments};
use crate::model::{CommentaryReviewWarning, CommentaryStatus, LockMode, Note};
use crate::pinlock::BookKey;
use crate::storage::{Book, NoteStore};

use super::note_body_sha256_hex;
use super::protected_markup::protected_markup_changed;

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
    store_llm_result_as_commentary_with_pin_key(
        book,
        proposal,
        job_id,
        approves_commentary_id,
        None,
    )
}

/// [`store_llm_result_as_commentary`] with the PIN session key, if the session holds one. A
/// PIN-locked target is refused without it; with it the result is stored sealed (the returned
/// commentary DTO is then blanked, like any locked note's).
pub fn store_llm_result_as_commentary_with_pin_key(
    book: &Book,
    proposal: &Proposal,
    job_id: Option<&str>,
    approves_commentary_id: Option<&NoteId>,
    pin_key: Option<&BookKey>,
) -> CoreResult<StoredLlmResult> {
    if proposal.task == LlmTask::ImportSplit {
        return Err(CoreError::Llm(
            "import_split results are committed through the text import flow".to_string(),
        ));
    }
    if proposal.task == LlmTask::Unify {
        return Err(CoreError::Llm(
            "unify drafts fill the merge preview and are committed through the merge".to_string(),
        ));
    }
    let stored_parent = book.store.read_note(&proposal.target)?;
    let (parent, seal_key) = readable_parent(&stored_parent, pin_key, || {
        "this note is PIN-locked; unlock it before running AI tools on it".to_string()
    })?;

    let (stored_proposal, warnings) = proposal_ready_for_review(proposal, &parent);
    let mut commentary = build_proposal_commentary(
        book,
        &parent,
        seal_key.is_some(),
        &stored_proposal,
        job_id,
        approves_commentary_id,
    )?;
    if !warnings.is_empty() {
        record_review_warnings(&mut commentary, proposal, &warnings)?;
    }
    // One write, sealed first when the parent is locked: no plaintext copy ever reaches disk.
    let commentary = save_new_commentary_sealed_when(book, commentary, seal_key)?;
    let commentary_dto = NoteDto::from_note(&commentary);

    let auto_applied_note = auto_accept_if_allowed(
        book,
        proposal,
        &parent,
        seal_key.is_some(),
        &commentary_dto,
        &warnings,
    )?;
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
    if proposal.task.replaces_body() {
        stored.content = reply_body_without_wrapping_fence(&stored.content, &parent.body);
    }
    if proposal.truncated {
        warnings.push(CommentaryReviewWarning::Truncated);
    }
    if stored.content.trim().is_empty() {
        warnings.push(CommentaryReviewWarning::EmptyReply);
    }
    if is_applicable_proposal(proposal.task) && base_is_stale(proposal, parent) {
        warnings.push(CommentaryReviewWarning::StaleBase);
    }
    if matches!(proposal.task, LlmTask::Grammar | LlmTask::Rewrite)
        && protected_markup_changed(strip_comments(&parent.body).trim(), &stored.content)
    {
        warnings.push(CommentaryReviewWarning::ProtectedMarkupChanged);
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

/// A body reply wrapped whole in a code fence has the fence removed, unless the note's own body
/// is one whole fenced block: a code-only note keeps its fence.
fn reply_body_without_wrapping_fence(reply: &str, parent_body: &str) -> String {
    let visible_parent_body = strip_comments(parent_body);
    let parent_is_one_fenced_block =
        unwrap_whole_reply_fence(&visible_parent_body) != visible_parent_body.trim();
    if parent_is_one_fenced_block {
        reply.to_string()
    } else {
        unwrap_whole_reply_fence(reply).to_string()
    }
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
/// shown to be safe to overwrite. A task that reads or replaces the summary (Summarize,
/// GenerateFromSummary) is also stale when the summary was edited while the model ran.
fn base_is_stale(proposal: &Proposal, parent: &Note) -> bool {
    let body_is_stale =
        proposal.base_body_sha256.as_deref() != Some(note_body_sha256_hex(&parent.body).as_str());
    let summary_is_stale = proposal.task.result_depends_on_summary()
        && proposal.base_summary_sha256.as_deref()
            != Some(note_body_sha256_hex(&parent.summary).as_str());
    body_is_stale || summary_is_stale
}

/// Record `warnings` on the commentary before it is saved. For a stale body proposal the merge base that
/// commentary creation captured is the *current* body, which would make apply treat the result
/// as fresh (or CRDT-merge it as a replacement) and overwrite the edits made during generation.
/// So the base is reset to the generation-time hash and the current-body snapshot is dropped:
/// apply then refuses it as stale unless the user forces the replacement after review.
fn record_review_warnings(
    commentary: &mut Note,
    proposal: &Proposal,
    warnings: &[CommentaryReviewWarning],
) -> CoreResult<()> {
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
    Ok(())
}

/// Apply the stored proposal when `auto_accept` is on and it is safe to do without review. The
/// apply itself is [`apply_commentary`], so its own guards still run; a refusal there leaves the
/// result as a proposal rather than failing the job that produced it.
fn auto_accept_if_allowed(
    book: &Book,
    proposal: &Proposal,
    parent: &Note,
    parent_is_pin_locked: bool,
    commentary: &NoteDto,
    warnings: &[CommentaryReviewWarning],
) -> CoreResult<Option<NoteDto>> {
    if let Some(reason) = auto_accept_blocker(
        book,
        proposal,
        parent,
        parent_is_pin_locked,
        commentary,
        warnings,
    ) {
        tracing::debug!(commentary = %commentary.id, reason, "llm: result kept as a proposal");
        return Ok(None);
    }
    // The replaced body or summary is archived by the apply itself (manual applies need it too).
    match apply_commentary(book, &commentary.id, ApplyCommentaryOptions::default()) {
        Ok(updated) => Ok(Some(updated)),
        Err(error) => {
            tracing::warn!(
                commentary = %crate::log_redaction::loggable(&commentary.id),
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
    parent_is_pin_locked: bool,
    commentary: &NoteDto,
    warnings: &[CommentaryReviewWarning],
) -> Option<&'static str> {
    if !book.config.llm.auto_accept {
        return Some("auto_accept is off");
    }
    // The user unlocked the note to run one tool; changing its protected text still takes their
    // explicit apply.
    if parent_is_pin_locked {
        return Some("PIN-locked notes are never auto-accepted");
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
