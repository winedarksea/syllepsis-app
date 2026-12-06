//! Commentary child-object behavior.
//!
//! Commentary lives in `_commentary/` and is linked to a parent note by typed frontmatter. It is
//! used for AI results, user comments, locked-note edit drafts, and pinned footnotes.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::llm::{parse_category_list, parse_fact_check_response, LlmTask, Proposal};
use crate::model::{
    CommentaryKind, CommentaryMetadata, CommentarySource, CommentaryStatus, CommentaryTargetField,
    FactCheckAssessment, LockMode, Note, ObjectType,
};
use crate::storage::{Book, NoteStore};

mod merge_base;
use merge_base::{attach_merge_base, body_after_apply};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApplyCommentaryOptions {
    /// Permit a stale body proposal to replace the current body when CRDT merge is unavailable.
    pub force_replace: bool,
    /// Explicit user/tool confirmation that a fact-check gate has passed.
    pub fact_check_passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentarySummary {
    pub id: String,
    pub title: String,
    pub body: String,
    pub metadata: CommentaryMetadata,
    pub created: chrono::DateTime<Utc>,
    pub updated: chrono::DateTime<Utc>,
}

pub fn list_commentary(
    book: &Book,
    parent_note_id: &str,
    include_resolved: bool,
) -> CoreResult<Vec<CommentarySummary>> {
    let parent = NoteId::parse(parent_note_id)?;
    let mut commentary = book
        .read_all_commentary_notes()?
        .into_iter()
        .filter_map(|note| summary_if_matches_parent(note, &parent, include_resolved))
        .collect::<Vec<_>>();
    commentary.sort_by(|a, b| b.created.cmp(&a.created));
    Ok(commentary)
}

pub fn get_commentary(book: &Book, commentary_id: &str) -> CoreResult<NoteDto> {
    let note = book.read_commentary_note(&NoteId::parse(commentary_id)?)?;
    Ok(NoteDto::from_note(&note))
}

pub fn create_commentary(
    book: &Book,
    parent_note_id: &str,
    kind: CommentaryKind,
    body: &str,
) -> CoreResult<NoteDto> {
    let parent = book.store.read_note(&NoteId::parse(parent_note_id)?)?;
    refuse_commentary_on_pin_locked_parent(&parent)?;
    let mut metadata = CommentaryMetadata::new(parent.id.clone(), kind, CommentarySource::User);
    if kind == CommentaryKind::Proposal {
        metadata.target_field = Some(CommentaryTargetField::Body);
        attach_merge_base(book, &parent, &mut metadata)?;
        if parent.metadata.lifecycle.lock == LockMode::UnlockDelay {
            metadata.status = CommentaryStatus::Locked;
        }
    }
    let title = format!("{} on {}", label_for_kind(kind), parent.title);
    let mut note = book.new_commentary_note(title, metadata)?;
    note.body = body.to_string();
    book.save_commentary_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

/// Edit a commentary's user-facing text (title, summary, body, categories).
///
/// Everything else is taken from the stored copy: the commentary metadata (status, parent,
/// merge base, fact-check verdict) drives the apply gates, so a client must not be able to
/// reopen a resolved proposal, retarget it, or forge a fresh merge base or passing verdict.
pub fn update_commentary(book: &Book, commentary: NoteDto) -> CoreResult<NoteDto> {
    let incoming = commentary.into_note(book.config.markdown.dialect_version.clone())?;
    if incoming.object_type != ObjectType::Commentary {
        return Err(CoreError::InvalidBook(
            "update_commentary only accepts commentary objects".to_string(),
        ));
    }
    let mut note = book.read_commentary_note(&incoming.id)?;
    let parent_note_id = commentary_metadata_ref(&note)?.parent_note_id.clone();
    if note.is_pin_locked() {
        return Err(CoreError::Locked(
            "this commentary is sealed with its PIN-locked note; unlock the note to edit it"
                .to_string(),
        ));
    }
    // The parent must be readable: a parent file the store could not index (a conflict marker in
    // its frontmatter) hides its PIN lock, and a missing parent leaves nothing to check.
    let parent = book.store.read_note(&parent_note_id)?;
    refuse_commentary_on_pin_locked_parent(&parent)?;
    let body_changed = note.body != incoming.body;
    note.title = incoming.title;
    note.summary = incoming.summary;
    note.body = incoming.body;
    note.categories = incoming.categories;
    note.metadata.dates.updated = Utc::now();
    book.save_commentary_note(&note)?;
    if body_changed && commentary_metadata_ref(&note)?.kind == CommentaryKind::Proposal {
        unlink_fact_checks_approving(book, &note.id)?;
    }
    Ok(NoteDto::from_note(&note))
}

/// A fact-check vouches for the text it checked. Once a proposal's body changes, its approving
/// fact-checks stop approving it (they stay as feedback), so the fact-check gate asks for a new
/// check of the edited text instead of letting an old verdict pass it.
fn unlink_fact_checks_approving(book: &Book, proposal_id: &NoteId) -> CoreResult<()> {
    for mut fact_check in book.read_all_commentary_notes()? {
        let Some(meta) = fact_check.commentary.as_mut() else {
            continue;
        };
        let approves_this_proposal = meta
            .approves_commentary_id
            .as_ref()
            .is_some_and(|approved| approved.same_identity(proposal_id));
        if !approves_this_proposal {
            continue;
        }
        meta.approves_commentary_id = None;
        fact_check.metadata.dates.updated = Utc::now();
        book.save_commentary_note(&fact_check)?;
    }
    Ok(())
}

pub fn apply_commentary(
    book: &Book,
    commentary_id: &str,
    options: ApplyCommentaryOptions,
) -> CoreResult<NoteDto> {
    let commentary_id = NoteId::parse(commentary_id)?;
    let mut commentary = book.read_commentary_note(&commentary_id)?;
    let meta = commentary_metadata_ref(&commentary)?.clone();
    if matches!(
        meta.status,
        CommentaryStatus::Merged | CommentaryStatus::Dismissed
    ) {
        return Err(CoreError::InvalidBook(format!(
            "commentary {commentary_id} is already {}; it cannot be applied again",
            if meta.status == CommentaryStatus::Merged {
                "merged"
            } else {
                "dismissed"
            }
        )));
    }
    let mut parent = book.store.read_note(&meta.parent_note_id)?;

    match meta.kind {
        CommentaryKind::Proposal => {
            apply_proposal_commentary(book, &mut parent, &commentary, &meta, &options)?
        }
        CommentaryKind::FactCheck
        | CommentaryKind::Critique
        | CommentaryKind::Comment
        | CommentaryKind::Footnote => {}
    }

    commentary
        .commentary
        .as_mut()
        .expect("checked above")
        .status = CommentaryStatus::Merged;
    commentary.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());
    commentary.metadata.dates.updated = Utc::now();
    book.save_commentary_note(&commentary)?;
    Ok(NoteDto::from_note(&parent))
}

pub fn dismiss_commentary(book: &Book, commentary_id: &str) -> CoreResult<NoteDto> {
    let mut commentary = book.read_commentary_note(&NoteId::parse(commentary_id)?)?;
    commentary_metadata_ref(&commentary)?;
    commentary
        .commentary
        .as_mut()
        .expect("checked above")
        .status = CommentaryStatus::Dismissed;
    commentary.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());
    commentary.metadata.dates.updated = Utc::now();
    book.save_commentary_note(&commentary)?;
    Ok(NoteDto::from_note(&commentary))
}

pub fn pin_commentary(book: &Book, commentary_id: &str) -> CoreResult<NoteDto> {
    let mut commentary = book.read_commentary_note(&NoteId::parse(commentary_id)?)?;
    let meta = commentary_metadata(&mut commentary)?;
    meta.status = CommentaryStatus::Pinned;
    meta.kind = CommentaryKind::Footnote;
    commentary.metadata.lifecycle.marked_for_deletion_at = None;
    commentary.metadata.dates.updated = Utc::now();
    book.save_commentary_note(&commentary)?;
    Ok(NoteDto::from_note(&commentary))
}

pub fn create_proposal_commentary(
    book: &Book,
    proposal: &Proposal,
    job_id: Option<&str>,
    approves_commentary_id: Option<&NoteId>,
) -> CoreResult<NoteDto> {
    let parent = book.store.read_note(&proposal.target)?;
    refuse_commentary_on_pin_locked_parent(&parent)?;
    let mut metadata = CommentaryMetadata::new(
        parent.id.clone(),
        kind_for_task(proposal.task),
        CommentarySource::Ai,
    );
    metadata.target_field = Some(target_field_for_task(proposal.task));
    metadata.job_id = job_id.map(str::to_string);
    metadata.task = Some(proposal.task.as_str().to_string());
    metadata.provider = Some(proposal.provider.clone());
    metadata.model = Some(proposal.model.clone());
    metadata.approves_commentary_id = approves_commentary_id.cloned();
    if proposal.task.replaces_body() {
        attach_merge_base(book, &parent, &mut metadata)?;
        if parent.metadata.lifecycle.lock == LockMode::UnlockDelay {
            metadata.status = CommentaryStatus::Locked;
        }
    }
    if metadata.target_field == Some(CommentaryTargetField::Summary) {
        // The generation-time hash, not the current summary's: a summary edited while the model
        // ran must make this proposal stale.
        metadata.base_summary_sha256 = proposal.base_summary_sha256.clone();
    }
    let commentary_body = if proposal.task == LlmTask::FactCheck {
        let (assessment, notes) = parse_fact_check_response(&proposal.content);
        metadata.fact_check_assessment = Some(assessment);
        metadata.fact_check_passed = Some(matches!(
            assessment,
            FactCheckAssessment::StrongEvidence
                | FactCheckAssessment::SomeQuestionablePoints
                | FactCheckAssessment::NoCheckableClaims
        ));
        notes
    } else {
        proposal.content.clone()
    };

    let title = format!("{} proposal for {}", proposal.task.as_str(), parent.title);
    let mut commentary = book.new_commentary_note(title, metadata)?;
    commentary.body = commentary_body;
    commentary.metadata.authorship.ai_generated = true;
    book.save_commentary_note(&commentary)?;
    Ok(NoteDto::from_note(&commentary))
}

pub fn create_previous_version_commentary(
    book: &Book,
    parent: &Note,
    body: &str,
) -> CoreResult<()> {
    create_previous_field_version_commentary(book, parent, CommentaryTargetField::Body, body)
}

/// Keep `previous_text` of `field` as a pinned footnote before an apply replaces it, so the user
/// can recover what they had (the body's text, or a hand-written summary).
pub fn create_previous_field_version_commentary(
    book: &Book,
    parent: &Note,
    field: CommentaryTargetField,
    previous_text: &str,
) -> CoreResult<()> {
    refuse_commentary_on_pin_locked_parent(parent)?;
    let mut metadata = CommentaryMetadata::new(
        parent.id.clone(),
        CommentaryKind::Footnote,
        CommentarySource::Ai,
    );
    metadata.status = CommentaryStatus::Pinned;
    metadata.target_field = Some(field);
    let title = match field {
        CommentaryTargetField::Summary => format!("Previous summary of {}", parent.title),
        CommentaryTargetField::Body | CommentaryTargetField::Categories => {
            format!("Previous version of {}", parent.title)
        }
    };
    let mut commentary = book.new_commentary_note(title, metadata)?;
    commentary.body = previous_text.to_string();
    commentary.metadata.authorship.ai_generated = true;
    book.save_commentary_note(&commentary)?;
    Ok(())
}

pub fn mark_parent_commentary_for_deletion(book: &Book, parent_note_id: &str) -> CoreResult<()> {
    let parent = NoteId::parse(parent_note_id)?;
    for mut commentary in book.read_all_commentary_notes()? {
        if commentary
            .commentary
            .as_ref()
            .is_some_and(|meta| meta.parent_note_id.same_identity(&parent))
        {
            commentary.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());
            commentary.metadata.dates.updated = Utc::now();
            book.save_commentary_note(&commentary)?;
        }
    }
    Ok(())
}

pub fn restore_parent_commentary_from_deletion(
    book: &Book,
    parent_note_id: &str,
) -> CoreResult<()> {
    let parent = NoteId::parse(parent_note_id)?;
    for mut commentary in book.read_all_commentary_notes()? {
        let Some(metadata) = commentary.commentary.as_ref() else {
            continue;
        };
        if !metadata.parent_note_id.same_identity(&parent) {
            continue;
        }
        if matches!(
            metadata.status,
            CommentaryStatus::Merged | CommentaryStatus::Dismissed
        ) {
            continue;
        }
        commentary.metadata.lifecycle.marked_for_deletion_at = None;
        commentary.metadata.dates.updated = Utc::now();
        book.save_commentary_note(&commentary)?;
    }
    Ok(())
}

pub fn delete_parent_commentary_now(book: &Book, parent_note_id: &str) -> CoreResult<()> {
    let parent = NoteId::parse(parent_note_id)?;
    for commentary in book.read_all_commentary_notes()? {
        if commentary
            .commentary
            .as_ref()
            .is_some_and(|meta| meta.parent_note_id.same_identity(&parent))
        {
            book.delete_commentary_note(&commentary.id)?;
        }
    }
    Ok(())
}

fn apply_proposal_commentary(
    book: &Book,
    parent: &mut Note,
    commentary: &Note,
    meta: &CommentaryMetadata,
    options: &ApplyCommentaryOptions,
) -> CoreResult<()> {
    if parent.is_pin_locked() {
        // Core holds no key here: writing the proposal would put plaintext under the note's
        // encryption metadata and make it impossible to unlock.
        return Err(CoreError::Locked(format!(
            "'{}' is PIN-locked; unlock it before applying commentary to it",
            parent.title
        )));
    }
    if commentary.is_pin_locked() {
        return Err(CoreError::Locked(
            "this commentary is still sealed; unlock its note before applying it".to_string(),
        ));
    }

    let target_field = meta.target_field.unwrap_or(CommentaryTargetField::Body);
    let fact_check_passed =
        options.fact_check_passed || fact_check_passes_for(book, &commentary.id)?;
    // Gate every target on the parent's live lock, not the commentary's creation-time status: the
    // delay belongs to the note, not to a field, and a proposal written before the lock was set
    // must wait like any other (`guard_locked_merge` also runs the delay from `lock_set_at`). The
    // delay runs from the last edit of the proposal (an edited proposal is a new proposal);
    // `updated` never precedes `created`, so other bumps only push the gate later. The same guard
    // enforces the fact-check gate.
    crate::app::lifecycle::guard_locked_merge(
        parent,
        commentary
            .metadata
            .dates
            .updated
            .max(commentary.metadata.dates.created),
        fact_check_passed,
        &book.config.privacy,
        Utc::now(),
    )?;

    match target_field {
        CommentaryTargetField::Body => {
            parent.body = body_after_apply(book, parent, commentary, meta, options)?;
            parent.metadata.authorship.ai_generated |= meta.source == CommentarySource::Ai;
        }
        CommentaryTargetField::Summary => {
            refuse_stale_summary_proposal(parent, meta, options)?;
            if !parent.summary.trim().is_empty() && parent.summary != commentary.body {
                create_previous_field_version_commentary(
                    book,
                    parent,
                    CommentaryTargetField::Summary,
                    &parent.summary,
                )?;
            }
            parent.summary = commentary.body.clone();
        }
        CommentaryTargetField::Categories => {
            for tag in parse_category_list(&commentary.body) {
                if !parent.categories.contains(&tag) {
                    parent.categories.push(tag);
                }
            }
        }
    }
    parent.metadata.dates.updated = Utc::now();
    book.save_note(parent)?;
    Ok(())
}

/// A summary proposal replaces the whole summary, so one generated against a summary that has
/// since changed (or against an unknown one) would silently drop the user's edit. Refuse unless
/// the user asked to replace after reviewing it.
fn refuse_stale_summary_proposal(
    parent: &Note,
    meta: &CommentaryMetadata,
    options: &ApplyCommentaryOptions,
) -> CoreResult<()> {
    let current_summary_hash = sha256_hex(&parent.summary);
    if options.force_replace
        || meta.base_summary_sha256.as_deref() == Some(current_summary_hash.as_str())
    {
        return Ok(());
    }
    Err(CoreError::InvalidBook(
        "summary proposal is stale: the summary changed after it was generated; review it before \
         replacing the current summary"
            .to_string(),
    ))
}

/// Commentary children of a PIN-locked note are sealed under the book key, which core does not
/// hold at these call sites; a new plaintext child would leak what the lock protects (and the
/// parent's body here is ciphertext, so a merge base would be meaningless). The UI cannot show
/// a locked note's commentary anyway, so refuse rather than write.
fn refuse_commentary_on_pin_locked_parent(parent: &Note) -> CoreResult<()> {
    if parent.is_pin_locked() {
        return Err(CoreError::Locked(format!(
            "'{}' is PIN-locked; unlock it before adding commentary",
            parent.title
        )));
    }
    Ok(())
}

fn fact_check_passes_for(book: &Book, commentary_id: &NoteId) -> CoreResult<bool> {
    Ok(book.read_all_commentary_notes()?.into_iter().any(|note| {
        note.commentary.as_ref().is_some_and(|meta| {
            meta.kind == CommentaryKind::FactCheck
                && meta.status != CommentaryStatus::Dismissed
                && meta.fact_check_passed == Some(true)
                && meta
                    .approves_commentary_id
                    .as_ref()
                    .is_some_and(|approved| approved.same_identity(commentary_id))
        })
    }))
}

fn summary_if_matches_parent(
    note: Note,
    parent: &NoteId,
    include_resolved: bool,
) -> Option<CommentarySummary> {
    let metadata = note.commentary.clone()?;
    if !metadata.parent_note_id.same_identity(parent) {
        return None;
    }
    if !include_resolved
        && matches!(
            metadata.status,
            CommentaryStatus::Merged | CommentaryStatus::Dismissed
        )
    {
        return None;
    }
    if !include_resolved && note.metadata.lifecycle.marked_for_deletion_at.is_some() {
        return None;
    }
    Some(CommentarySummary {
        id: note.id.to_string(),
        title: note.title,
        body: note.body,
        metadata,
        created: note.metadata.dates.created,
        updated: note.metadata.dates.updated,
    })
}

fn commentary_metadata(note: &mut Note) -> CoreResult<&mut CommentaryMetadata> {
    note.commentary.as_mut().ok_or_else(|| {
        CoreError::InvalidBook("commentary note is missing commentary metadata".to_string())
    })
}

fn commentary_metadata_ref(note: &Note) -> CoreResult<&CommentaryMetadata> {
    note.commentary.as_ref().ok_or_else(|| {
        CoreError::InvalidBook("commentary note is missing commentary metadata".to_string())
    })
}

fn kind_for_task(task: LlmTask) -> CommentaryKind {
    match task {
        LlmTask::FactCheck => CommentaryKind::FactCheck,
        LlmTask::DevilsAdvocate => CommentaryKind::Critique,
        _ => CommentaryKind::Proposal,
    }
}

fn target_field_for_task(task: LlmTask) -> CommentaryTargetField {
    match task {
        LlmTask::Summarize => CommentaryTargetField::Summary,
        LlmTask::CategorySuggest => CommentaryTargetField::Categories,
        _ => CommentaryTargetField::Body,
    }
}

fn label_for_kind(kind: CommentaryKind) -> &'static str {
    match kind {
        CommentaryKind::Proposal => "Proposal",
        CommentaryKind::FactCheck => "Fact check",
        CommentaryKind::Critique => "Critique",
        CommentaryKind::Comment => "Comment",
        CommentaryKind::Footnote => "Footnote",
    }
}

fn sha256_hex(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_gates;

#[cfg(test)]
mod tests_lock_and_edit_gates;
