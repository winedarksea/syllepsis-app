//! Applying commentary to its parent note: the resolved-status check, the live lifecycle-lock
//! and fact-check gates, and the per-target write (body merge, summary, categories).
//!
//! A PIN-locked parent (or sealed commentary) needs the PIN session key: the parent and the
//! proposal are opened in memory, the change applied, the parent re-encrypted and the replaced
//! text archived sealed (`sealed.rs`). Without the key the apply is refused.

use chrono::Utc;

use super::merge_base::body_after_apply;
use super::sealed::{readable_parent, save_new_commentary_sealed_when, save_pin_locked_parent};
use super::{
    build_previous_field_version_commentary, commentary_metadata_ref, sha256_hex,
    ApplyCommentaryOptions,
};
use crate::app::dto::NoteDto;
use crate::app::llm::note_body_sha256_hex;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::llm::parse_category_list;
use crate::model::{
    CommentaryKind, CommentaryMetadata, CommentarySource, CommentaryStatus, CommentaryTargetField,
    Note,
};
use crate::pinlock::{unseal_commentary_note, BookKey};
use crate::storage::{Book, NoteStore};

/// Apply without a PIN session key: refuses a PIN-locked parent and sealed commentary.
pub fn apply_commentary(
    book: &Book,
    commentary_id: &str,
    options: ApplyCommentaryOptions,
) -> CoreResult<NoteDto> {
    apply_commentary_with_pin_key(book, commentary_id, options, None)
}

/// Apply with the PIN session key, if the session holds one. The returned DTO is built from the
/// note as stored, so a PIN-locked parent comes back blanked (the tauri boundary presents it).
pub fn apply_commentary_with_pin_key(
    book: &Book,
    commentary_id: &str,
    options: ApplyCommentaryOptions,
    pin_key: Option<&BookKey>,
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
    let stored_parent = book.store.read_note(&meta.parent_note_id)?;

    let parent = match meta.kind {
        CommentaryKind::Proposal => {
            apply_proposal_commentary(book, &stored_parent, &commentary, &options, pin_key)?
        }
        CommentaryKind::FactCheck
        | CommentaryKind::Critique
        | CommentaryKind::Comment
        | CommentaryKind::Footnote => stored_parent,
    };
    if let Some(key) = pin_key {
        // This save is the moment to seal a summary hash an older build left in clear.
        crate::pinlock::reseal_legacy_summary_hash(&mut commentary, key)?;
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

/// Returns the parent as saved (ciphertext when PIN-locked).
fn apply_proposal_commentary(
    book: &Book,
    stored_parent: &Note,
    stored_commentary: &Note,
    options: &ApplyCommentaryOptions,
    pin_key: Option<&BookKey>,
) -> CoreResult<Note> {
    // Without the key, writing the proposal would put plaintext under the note's encryption
    // metadata and make it impossible to unlock.
    let (mut parent, seal_key) = readable_parent(stored_parent, pin_key, || {
        format!(
            "'{}' is PIN-locked; unlock it before applying commentary to it",
            stored_parent.title
        )
    })?;
    let commentary = if stored_commentary.is_pin_locked() {
        let key = pin_key.ok_or_else(|| {
            CoreError::Locked(
                "this commentary is still sealed; unlock its note before applying it".to_string(),
            )
        })?;
        unseal_commentary_note(stored_commentary, key)?
    } else {
        stored_commentary.clone()
    };
    let mut meta = commentary_metadata_ref(&commentary)?.clone();
    if seal_key.is_some() {
        // A locked note's sidecar holds ciphertext history, so a base snapshot (from a proposal
        // made before the lock) has nothing to merge against: fresh replaces, stale needs a replace.
        meta.crdt_backend = None;
        meta.base_crdt_snapshot_b64 = None;
    }
    let commentary = &commentary;
    let meta = &meta;

    let target_field = meta.target_field.unwrap_or(CommentaryTargetField::Body);
    let fact_check_passed = options.fact_check_passed
        || fact_check_passes_for(book, &commentary.id, &commentary.body, pin_key)?;
    // Gate every target on the parent's live lock, not the commentary's creation-time status: the
    // delay belongs to the note, not to a field, and a proposal written before the lock was set
    // must wait like any other (`guard_locked_merge` also runs the delay from `lock_set_at`). The
    // delay runs from the last edit of the proposal (an edited proposal is a new proposal);
    // `updated` never precedes `created`, so other bumps only push the gate later. The same guard
    // enforces the fact-check gate.
    crate::app::lifecycle::guard_locked_merge(
        &parent,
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
            let applied_body = body_after_apply(book, &parent, commentary, meta, options)?;
            // Archive here, after every gate passed, so manual and automatic accepts both keep
            // the replaced text and a refused apply leaves no stray footnote.
            if !parent.body.trim().is_empty() && parent.body != applied_body {
                archive_previous_field_version(
                    book,
                    &parent,
                    CommentaryTargetField::Body,
                    &parent.body,
                    seal_key,
                )?;
            }
            parent.body = applied_body;
            parent.metadata.authorship.ai_generated |= meta.source == CommentarySource::Ai;
        }
        CommentaryTargetField::Summary => {
            refuse_stale_summary_proposal(&parent, meta, options)?;
            if !parent.summary.trim().is_empty() && parent.summary != commentary.body {
                archive_previous_field_version(
                    book,
                    &parent,
                    CommentaryTargetField::Summary,
                    &parent.summary,
                    seal_key,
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
    match seal_key {
        Some(key) => save_pin_locked_parent(book, stored_parent, &parent, key),
        None => {
            book.save_note(&parent)?;
            Ok(parent)
        }
    }
}

/// Keep the replaced text as a pinned footnote, sealed when the parent is PIN-locked: it is the
/// note's old text, so a plaintext copy would undo the lock.
fn archive_previous_field_version(
    book: &Book,
    plain_parent: &Note,
    field: CommentaryTargetField,
    previous_text: &str,
    seal_key: Option<&BookKey>,
) -> CoreResult<()> {
    let footnote =
        build_previous_field_version_commentary(book, plain_parent, field, previous_text)?;
    save_new_commentary_sealed_when(book, footnote, seal_key)?;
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

/// A passing, undismissed fact-check linked to `commentary_id` that judged exactly
/// `proposal_body`: a proposal edited during or after the check is not approved by it, and a
/// verdict from before checks were bound to their text (no hash) approves nothing. A sealed
/// check is read with `pin_key`; without it, it approves nothing.
pub(super) fn fact_check_passes_for(
    book: &Book,
    commentary_id: &NoteId,
    proposal_body: &str,
    pin_key: Option<&BookKey>,
) -> CoreResult<bool> {
    let proposal_body_sha256 = note_body_sha256_hex(proposal_body);
    for note in book.read_all_commentary_notes()? {
        let links_a_passing_check = note.commentary.as_ref().is_some_and(|meta| {
            meta.kind == CommentaryKind::FactCheck
                && meta.status != CommentaryStatus::Dismissed
                && meta.fact_check_passed == Some(true)
                && meta
                    .approves_commentary_id
                    .as_ref()
                    .is_some_and(|approved| approved.same_identity(commentary_id))
        });
        if !links_a_passing_check {
            continue;
        }
        let readable = match (note.is_pin_locked(), pin_key) {
            (false, _) => note,
            (true, Some(key)) => unseal_commentary_note(&note, key)?,
            (true, None) => continue,
        };
        let checked_hash = readable
            .commentary
            .as_ref()
            .and_then(|meta| meta.fact_checked_text_sha256.as_deref());
        if checked_hash == Some(proposal_body_sha256.as_str()) {
            return Ok(true);
        }
    }
    Ok(false)
}
