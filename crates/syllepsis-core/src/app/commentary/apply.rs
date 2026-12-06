//! Applying commentary to its parent note: the resolved-status check, the live lifecycle-lock
//! and fact-check gates, and the per-target write (body merge, summary, categories).

use chrono::Utc;

use super::merge_base::body_after_apply;
use super::{
    commentary_metadata_ref, create_previous_field_version_commentary, sha256_hex,
    ApplyCommentaryOptions,
};
use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::llm::parse_category_list;
use crate::model::{
    CommentaryKind, CommentaryMetadata, CommentarySource, CommentaryStatus, CommentaryTargetField,
    Note,
};
use crate::storage::{Book, NoteStore};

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
            let applied_body = body_after_apply(book, parent, commentary, meta, options)?;
            // Archive here, after every gate passed, so manual and automatic accepts both keep
            // the replaced text and a refused apply leaves no stray footnote.
            if !parent.body.trim().is_empty() && parent.body != applied_body {
                create_previous_field_version_commentary(
                    book,
                    parent,
                    CommentaryTargetField::Body,
                    &parent.body,
                )?;
            }
            parent.body = applied_body;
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
            for tag in parse_category_list(&commentary.body, &book.config.llm.category_reply_limits)
            {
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

pub(super) fn fact_check_passes_for(book: &Book, commentary_id: &NoteId) -> CoreResult<bool> {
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
