//! Save-time CRDT reconcile: folding an editor save through the note's sidecar, merging a stale
//! save three ways, and keeping a PIN-locked note's LWW sidecar current.

use super::*;

/// Fold an in-app save through the note's CRDT sidecar rather than a blind last-write-wins
/// overwrite, so Loro/LWW genuinely mediates concurrent *in-app* edits (not just sync passes).
///
/// `baseline_body` is the body the editor loaded. If `stored` still has that same body, this is
/// the ordinary case: the sidecar is simply kept current so the next sync pass has an accurate
/// record. If `stored`'s body has since diverged (another window saved, a plugin wrote through
/// `update_note`, or an external tool edited the file and a refresh picked it up), the body is
/// first resolved by [`three_way_merge_stale_save`], and only that result is recorded onto the
/// real sidecar as an ordinary local edit.
pub(super) fn reconcile_crdt_on_save(
    book: &Book,
    note: &mut Note,
    stored: &Note,
    baseline_body: &str,
) -> CoreResult<()> {
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let actor = crate::sync::actor_id_for(&book.root)?;
    let sidecar_path = layout::crdt_sidecar_path(&book.root, &note.id);

    if stored.body != baseline_body {
        note.body =
            three_way_merge_stale_save(book, backend.as_ref(), stored, baseline_body, &note.body)?;
    }

    // Load the real sidecar (never a text-rebuilt stand-in) so this device's Loro peer continues
    // its own op counter: a rebuilt history reuses (peer, counter) ids that other replicas already
    // hold with different content, and their later merges silently drop or misplace ops.
    let mut live_doc = match load_stored_crdt_sidecar(backend.as_ref(), &actor, &sidecar_path)? {
        StoredCrdtSidecar::Loaded(doc) => doc,
        StoredCrdtSidecar::Missing => backend.new_document(&actor, &stored.body),
        StoredCrdtSidecar::Unreadable(error) => {
            warn_unreadable_crdt_sidecar(&sidecar_path, &error, "the note text is still saved");
            return Ok(());
        }
    };
    live_doc.set_text(&note.body);
    write_atomic(&sidecar_path, &live_doc.snapshot()?)?;
    Ok(())
}

/// Merge the disk body and the editor body against the editor's `baseline_body` ancestor and
/// return the result. Loro folds both edits together; the LWW default can only pick one
/// whole-body winner, so the loser is preserved as a commentary `Proposal` rather than discarded.
///
/// The ancestor is rebuilt from text, so these replicas must never share a peer with a real
/// sidecar: every actor derives from a per-merge key, and none of these documents is persisted
/// or merged into the live sidecar. The `-disk`/`-editor` suffixes keep LWW's actor tie-break
/// (editor wins a same-millisecond tie).
fn three_way_merge_stale_save(
    book: &Book,
    backend: &dyn crate::crdt::CrdtBackend,
    stored: &Note,
    baseline_body: &str,
    editor_body: &str,
) -> CoreResult<String> {
    let merge_key = format!(
        "reconcile-{}-{}",
        stored.id.ulid(),
        sha256_hex_of_parts(&[baseline_body, &stored.body, editor_body])
    );
    let ancestor_actor = crate::crdt::ActorId::new(format!("{merge_key}-ancestor"));
    let ancestor_snapshot = backend
        .new_document(&ancestor_actor, baseline_body)
        .snapshot()?;

    let disk_actor = crate::crdt::ActorId::new(format!("{merge_key}-disk"));
    let mut disk_doc = backend.load_document(&disk_actor, &ancestor_snapshot)?;
    disk_doc.set_text(&stored.body);

    let editor_actor = crate::crdt::ActorId::new(format!("{merge_key}-editor"));
    let mut editor_doc = backend.load_document(&editor_actor, &ancestor_snapshot)?;
    editor_doc.set_text(editor_body);

    disk_doc.merge(&editor_doc.snapshot()?)?;
    let merged_body = disk_doc.text();

    if backend.name() == crate::crdt::LWW_BACKEND {
        // Whichever side merge didn't pick lost its edit outright. Preserve that loser as a
        // proposal so the user can review and reapply it (identical bodies have no loser).
        let loser_body = if merged_body == editor_body {
            (stored.body != merged_body).then_some(stored.body.as_str())
        } else {
            Some(editor_body)
        };
        if let Some(loser_body) = loser_body {
            crate::app::commentary::create_commentary(
                book,
                stored.id.as_str(),
                crate::model::CommentaryKind::Proposal,
                loser_body,
            )?;
        }
    }
    Ok(merged_body)
}

/// Keep a PIN-locked note's whole-body LWW sidecar in step with its new ciphertext. LWW is used
/// regardless of the book's backend, matching `pinlock::set_note_pin_locked` and the sync engine.
pub(crate) fn refresh_pin_locked_sidecar(book: &Book, note: &Note) -> CoreResult<()> {
    let actor = crate::sync::actor_id_for(&book.root)?;
    let sidecar_path = layout::crdt_sidecar_path(&book.root, &note.id);
    let backend = crate::crdt::LwwBackend;
    let mut doc = match load_stored_crdt_sidecar(&backend, &actor, &sidecar_path)? {
        StoredCrdtSidecar::Loaded(doc) => doc,
        StoredCrdtSidecar::Missing => backend.new_document(&actor, &note.body),
        StoredCrdtSidecar::Unreadable(error) => {
            warn_unreadable_crdt_sidecar(&sidecar_path, &error, "the note text is still saved");
            return Ok(());
        }
    };
    doc.set_text(&note.body);
    write_atomic(&sidecar_path, &doc.snapshot()?)
}

/// Hex SHA-256 over length-prefixed parts, so different splits of the same bytes never collide.
pub(crate) fn sha256_hex_of_parts(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}
