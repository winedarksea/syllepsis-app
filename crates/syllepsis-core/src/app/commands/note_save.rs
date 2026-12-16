//! `update_note`: persisting an editor save under the stored note's protection policies.

use super::save_reconcile::{reconcile_crdt_on_save, refresh_pin_locked_sidecar};
use super::*;

/// Persist edits to a note. A save that matches the stored note is a no-op on disk (see
/// [`is_unchanged_from_stored_note`]). Otherwise bumps the updated timestamp and folds any inline `#tags` in the
/// body into the category set (object-types.md: inline categories merge into the loose array).
///
/// Two policies are enforced here against the *stored* note: a locked note's body is protected
/// from direct edits (privacy-security.md — body changes must go through unlock or a proposed
/// rewrite), and editing a knowledge-pack note marks it `locally_modified` so a later pack-version
/// re-import will not overwrite the user's change (core-concepts.md).
///
/// When `dto.baseline_body` is present (the body the editor loaded), the save is folded through
/// the CRDT sidecar instead of a blind overwrite — see [`reconcile_crdt_on_save`] — so a stale
/// editor tab merges against concurrent changes rather than silently destroying them.
///
/// Removing the save's last reference to a bare default category deletes that category file here
/// (a whole-book scan). Callers on a latency-sensitive path use
/// [`update_note_deferring_category_cleanup`] and run the cleanup later instead.
pub fn update_note(book: &Book, dto: NoteDto) -> CoreResult<NoteDto> {
    let outcome = update_note_deferring_category_cleanup(book, dto)?;
    if outcome.category_cleanup_needed {
        cleanup_unused_default_categories(book)?;
    }
    Ok(outcome.note)
}

/// What [`update_note_deferring_category_cleanup`] saved, and whether the caller still owes a
/// [`cleanup_unused_default_categories`] pass.
#[derive(Debug, Clone)]
pub struct NoteSaveOutcome {
    pub note: NoteDto,
    /// True when the save dropped one of the note's categories, so a
    /// bare default category may now be unused. A save that only adds or keeps references cannot
    /// make any category newly unused, so it skips the cleanup's whole-book scan.
    pub category_cleanup_needed: bool,
}

/// [`update_note`] without the unused-category cleanup: the caller runs
/// [`cleanup_unused_default_categories`] when `category_cleanup_needed` says so. The editor's
/// autosave uses this so a text edit never pays for a whole-book scan (plus the store rescan it
/// starts with, which made every derived search cache rebuild from scratch).
pub fn update_note_deferring_category_cleanup(
    book: &Book,
    dto: NoteDto,
) -> CoreResult<NoteSaveOutcome> {
    let baseline_body = dto.baseline_body.clone();
    let mut note = dto.into_note(book.config.markdown.dialect_version.clone())?;
    if matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing)
        && note.metadata.lifecycle.archived
    {
        return Err(CoreError::InvalidBook(
            "pictures and drawings cannot be archived; delete them instead".to_string(),
        ));
    }
    // Refresh the cosmetic slug so the filename tracks the current title.
    note.id = note.id.with_regenerated_slug(&note.title);
    // `update_note` only edits notes that exist: creation goes through `create_note*`. A note
    // that vanished (deleted by sync) must not be silently recreated without its encryption
    // metadata, and an unparseable one (e.g. a git conflict in the frontmatter) must not be
    // overwritten by the next autosave, so both refuse instead of skipping every guard below.
    let stored = book.store.read_note_if_exists(&note.id)?.ok_or_else(|| {
        CoreError::NotFound(format!(
            "note {} no longer exists on disk; refusing to recreate it from an editor save",
            note.id.as_str()
        ))
    })?;
    // The DTO never carries unknown frontmatter keys; carry the stored ones over so a UI save
    // does not drop keys written by a newer build, a sync peer, or another editor.
    note.extra = stored.extra.clone();
    note.metadata.restore_unknown_keys_from(&stored.metadata);
    // Lock state changes only through `app::lifecycle::set_note_lock`, which enforces the
    // confirmation delay on downgrades; a stale or crafted editor DTO must not drop it.
    note.metadata
        .lifecycle
        .keep_lock_state_from(&stored.metadata.lifecycle);
    // The merge redirect is set by a merge and cleared by restore only, so a stale editor DTO
    // cannot detach a merged source from its target (or forge a redirect).
    note.metadata.lifecycle.merged_into = stored.metadata.lifecycle.merged_into.clone();
    // Trash changes only through `request_deletion` / `restore_note`: an autosave of an editor DTO
    // loaded before the note was trashed elsewhere must not silently pull it back out of Trash.
    note.metadata.lifecycle.marked_for_deletion_at =
        stored.metadata.lifecycle.marked_for_deletion_at;
    // "Keep as reference" has no control in the editor: it changes only through
    // `app::lifecycle::set_note_reference_only`, so an editor DTO loaded before the Notebox set it
    // cannot silently put the note back into To place.
    note.metadata.lifecycle.reference_only = stored.metadata.lifecycle.reference_only;
    // Provenance is written by the importer, not the editor, so an editor DTO that predates the
    // field (or was crafted) cannot erase or forge where a note came from.
    note.metadata.origin = stored.metadata.origin.clone();
    // The handoff record is computed when a task is finished into a follow-up; an editor DTO
    // loaded before that cannot erase it, and no client can invent its counts. Restored before
    // the reopening check below, which marks it.
    note.metadata.handoff = stored.metadata.handoff.clone();
    // Never in the DTO at all: the event for a status changed in this save is added below.
    note.metadata.task_history = crate::app::tasks::known_task_events(&stored.metadata);
    // The book position changes only through the placement commands (`place_note`,
    // `remove_note_from_book`, `set_prior`, …), which also re-point successors. An editor DTO
    // still carrying the `prior` it loaded would otherwise undo a placement made meanwhile.
    note.prior = stored.prior.clone();
    // Finishing or reopening a task from the editor is recorded exactly as the board's status
    // command does. The editor's save names no day, so it is this device's own.
    crate::app::tasks::record_task_finish_or_reopening(
        stored.metadata.status,
        &mut note.metadata,
        chrono::Local::now().date_naive(),
    );
    if stored.is_pin_locked() {
        // A locked note's summary/body can only change via the pin-lock re-encrypt path
        // (`pinlock::encrypt_for_save`), which stamps `dto.encryption` with a key_id matching
        // the note's before calling into this function. Any other caller — a plain
        // title/category edit while the session is locked, a stale/blanked DTO, a plugin write
        // — gets the stored ciphertext preserved untouched rather than clobbered with a
        // placeholder. This is the core-level safety net behind the tauri boundary's own
        // "session locked" rejection (privacy-security.md "PIN-Locked Notes").
        //
        // A genuine re-encrypt keeps a field's stored nonce only together with its stored
        // ciphertext (`encrypt_for_save` re-encrypts changed fields under a fresh nonce). A
        // blanked DTO (`NoteDto::from_note` of a locked note) carries the stored `encryption`
        // but empty fields; matching on `key_id` alone would save those empty strings under the
        // old nonces and make the note undecryptable.
        let is_genuine_reencrypt = note.encryption.as_ref().is_some_and(|meta| {
            stored.encryption.as_ref().is_some_and(|stored_meta| {
                stored_meta.key_id == meta.key_id
                    && (meta.summary_nonce != stored_meta.summary_nonce
                        || note.summary == stored.summary)
                    && (meta.body_nonce != stored_meta.body_nonce || note.body == stored.body)
            })
        });
        if is_genuine_reencrypt && note.body == stored.body {
            note.metadata.locked_asset_refs = stored.metadata.locked_asset_refs.clone();
        }
        if !is_genuine_reencrypt {
            note.summary = stored.summary.clone();
            note.body = stored.body.clone();
            note.encryption = stored.encryption.clone();
            // The refs describe the kept ciphertext's plaintext, so they travel with it.
            note.metadata.locked_asset_refs = stored.metadata.locked_asset_refs.clone();
        }
    } else if note.encryption.is_some() {
        return Err(CoreError::PinLock(
            "cannot lock a note via update_note; use app::pinlock::set_note_pin_locked".to_string(),
        ));
    }
    if stored.is_pin_locked()
        && stored.metadata.lifecycle.lock != LockMode::None
        && stored.body != note.body
    {
        // `encrypt_for_save` keeps the stored nonce+ciphertext when the plaintext is unchanged,
        // so differing ciphertext means a real body edit. The proposal path below cannot take
        // it: the proposal would hold ciphertext bound to a nonce that is then discarded, and
        // core has no key to store a plaintext proposal encrypted. Refuse instead.
        return Err(CoreError::Locked(format!(
            "'{}' is PIN-locked and has a lifecycle lock; remove one of the locks before \
             editing its body",
            stored.title
        )));
    }
    if stored.metadata.lifecycle.lock != LockMode::None && stored.body != note.body {
        crate::app::commentary::create_commentary(
            book,
            stored.id.as_str(),
            crate::model::CommentaryKind::Proposal,
            &note.body,
        )?;
        note.body = stored.body.clone();
    }
    // Remove categories that existed only because of a body #tag that has since been deleted.
    // A PIN-locked body is ciphertext, so it has no tags to compare or fold in. The stored side
    // also counts tags inside code: builds before code masking derived categories from them
    // (`#include` in a fence), and this is what lets the next save drop those.
    if !stored.is_pin_locked() {
        let old_body_cats = dialect::extract_categories_including_code_regions(&stored.body);
        let new_body_cats = dialect::extract_categories(&note.body);
        let dropped: Vec<String> = old_body_cats
            .into_iter()
            .filter(|c| !new_body_cats.contains(c))
            .collect();
        note.categories.retain(|c| !dropped.contains(c));
        merge_inline_categories(&mut note);
    }
    // Arm the flag the doc comment above already promises: a body edit to a pack member marks
    // it so a later re-import doesn't overwrite the change. Defense-in-depth alongside the
    // manifest-baseline hash check in `pack::note_import_status` — this flag travels with the
    // note's own frontmatter, so it protects the edit on a second device even before the synced
    // `_packs/` manifest reaches it.
    if !stored.metadata.packs.packs.is_empty() && stored.body != note.body {
        note.metadata.packs.locally_modified = true;
    }
    // A save that changes nothing the user can see must not touch disk: a timestamp bump alone
    // would rewrite the file (normalising CRLF/BOM bytes), churn sync and git, and wake watchers.
    // Compared after the policies above so a locked note is judged on its kept ciphertext, never
    // on plaintext.
    if is_unchanged_from_stored_note(&note, &stored) {
        let category_privacy = crate::app::search::category_privacy_flags(book)?;
        // A category may have become hiding or search-excluded since the last edit; a clean save
        // still clears that note's index and vector artifacts. It writes no note file.
        crate::app::search::purge_artifacts_if_withheld_by_category(
            book,
            &stored,
            &category_privacy,
        )?;
        return Ok(NoteSaveOutcome {
            note: NoteDto::with_hidden_by_categories(&stored, &category_privacy),
            category_cleanup_needed: false,
        });
    }
    note.metadata.dates.updated = Utc::now();
    ensure_categories_declared(book, &note.categories)?;
    if stored.is_pin_locked() {
        // The editor's baseline is plaintext while the stored body is ciphertext, so a CRDT merge
        // would always look stale and merge ciphertext strings. Locked notes are whole-body LWW
        // (as in the sync engine); just keep that sidecar current with the new ciphertext.
        refresh_pin_locked_sidecar(book, &note)?;
    } else if let Some(baseline_body) = baseline_body {
        reconcile_crdt_on_save(book, &mut note, &stored, &baseline_body)?;
    }
    book.save_note(&note)?;
    let category_cleanup_needed = save_dropped_a_category_reference(&stored, &note);
    let category_privacy = crate::app::search::category_privacy_flags(book)?;
    // Tagging a note into a hiding or search-excluded category must not leave its plaintext in
    // the index or its vectors in a synced sidecar until the next prune.
    crate::app::search::purge_artifacts_if_withheld_by_category(book, &note, &category_privacy)?;
    // Annotated so the editor's "Hidden by category" badge follows a category edit on save.
    Ok(NoteSaveOutcome {
        note: NoteDto::with_hidden_by_categories(&note, &category_privacy),
        category_cleanup_needed,
    })
}

/// Whether `saved` dropped one of `stored`'s categories. Only a dropped reference can leave a
/// category unused; a save never changes `prior`, so a category `prior` cannot be dropped here.
fn save_dropped_a_category_reference(stored: &Note, saved: &Note) -> bool {
    stored
        .categories
        .iter()
        .any(|category| !saved.categories.contains(category))
}

/// Whether `candidate` (the note a save would write) equals the parsed stored note in every field
/// a save can change. Excluded are the stamps a save would refresh on its own: `updated` and the
/// book's current `markdown_version` (restamping an unchanged note is not an edit). Comparing
/// parsed notes, not bytes, keeps the reader's CRLF/BOM/final-newline normalisation from counting
/// as a change.
fn is_unchanged_from_stored_note(candidate: &Note, stored: &Note) -> bool {
    let mut candidate_with_stored_stamps = candidate.clone();
    candidate_with_stored_stamps.metadata.dates.updated = stored.metadata.dates.updated;
    candidate_with_stored_stamps
        .markdown_version
        .clone_from(&stored.markdown_version);
    candidate_with_stored_stamps == *stored
}

/// Fold inline `#tags` from the body into the note's category array (deduplicated).
pub(super) fn merge_inline_categories(note: &mut Note) {
    for tag in dialect::extract_categories(&note.body) {
        if !note.categories.contains(&tag) {
            note.categories.push(tag);
        }
    }
}

/// Test setup: [`update_note`], then the DTO's `prior` written as `set_prior` would. Fixtures
/// that build a book in one step used to get this from `update_note` itself, which now keeps the
/// stored `prior`.
#[cfg(test)]
pub(crate) fn update_note_with_prior(book: &Book, dto: NoteDto) -> CoreResult<NoteDto> {
    let prior = dto.prior.clone();
    let saved = update_note(book, dto)?;
    if saved.prior == prior {
        return Ok(saved);
    }
    set_prior(book, &saved.id, prior)
}
