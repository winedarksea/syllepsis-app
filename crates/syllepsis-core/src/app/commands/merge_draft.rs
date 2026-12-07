//! The merge preview: what merging some notes into a target would produce, without writing
//! anything. The user edits the draft, and [`super::merge_commit::commit_merge`] writes it,
//! refusing if the target or any source changed since the draft was made
//! ([`MergeDraft::base_content_hashes`]).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::body_rewrite_guards::{
    refuse_body_rewrite_of_lifecycle_locked_note, refuse_pin_locked_body_rewrite,
};
use super::merge_privacy::{strictest_privacy_for_merge, MergedPrivacy};
use super::save_reconcile::sha256_hex_of_parts;
use crate::app::search::category_privacy_flags;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Note, PriorRef};
use crate::search::CategoryPrivacyFlags;
use crate::sort;
use crate::storage::{Book, NoteStore};

/// Separator between the merged sections of the draft body (a markdown thematic break).
const MERGED_SECTION_SEPARATOR: &str = "\n\n---\n\n";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MergeNotesRequest {
    pub target_note_id: String,
    pub source_note_ids: Vec<String>,
}

/// A note that follows a source and will follow the source's nearest kept predecessor instead,
/// once the source is trashed. The same rule the render bridging applies to trashed notes; when
/// that predecessor is the target, the note follows the target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SuccessorRepoint {
    pub note_id: String,
    /// Empty when [`Self::title_withheld`]: a hidden, search-excluded or PIN-locked successor's
    /// title stays out of the preview, which shows only that a hidden note moves.
    pub note_title: String,
    pub title_withheld: bool,
    /// The successor's categories that hide it, for "Hidden by category X". Empty otherwise.
    pub hidden_by_categories: Vec<String>,
    /// The source it follows today.
    pub source_note_id: String,
    pub new_prior: PriorRef,
}

/// An editable merge preview. `title`, `summary`, `body` and `categories` are proposals the user
/// may change before commit; `privacy` and `successor_repoints` are informational and are
/// recomputed at commit, so a client can never lower the inherited privacy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MergeDraft {
    pub target_note_id: String,
    /// The requested sources, each once, without the target (compared by ULID).
    pub source_note_ids: Vec<String>,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub categories: Vec<String>,
    pub privacy: MergedPrivacy,
    /// Note id → [`merge_content_hash`] of the target and every source as read for this draft.
    pub base_content_hashes: BTreeMap<String, String>,
    pub successor_repoints: Vec<SuccessorRepoint>,
}

/// The target and the de-duplicated sources, each checked against the body-protection policies.
pub(super) struct MergeParticipants {
    pub target: Note,
    pub sources: Vec<Note>,
}

impl MergeParticipants {
    /// Read and check every participant. PIN-locked notes are refused on either side (their stored
    /// text is ciphertext), and the lifecycle gate runs on the sources as well as the target:
    /// their text moves and they are trashed, so a locked source refuses too.
    pub fn load(book: &Book, target_id: &str, source_ids: &[String]) -> CoreResult<Self> {
        let target_id = NoteId::parse(target_id)?;
        let target = book.store.read_note(&target_id)?;
        refuse_pin_locked_body_rewrite(
            &target,
            "cannot merge into a PIN-locked note; unlock it first",
        )?;
        refuse_body_rewrite_of_lifecycle_locked_note(book, &target)?;
        refuse_trashed_participant(&target, "merge into")?;
        let mut sources = Vec::new();
        for source_id in distinct_source_ids(&target_id, source_ids)? {
            let source = book.store.read_note(&source_id)?;
            refuse_pin_locked_body_rewrite(
                &source,
                "cannot merge a PIN-locked note; unlock it first",
            )?;
            refuse_body_rewrite_of_lifecycle_locked_note(book, &source)?;
            refuse_trashed_participant(&source, "merge")?;
            sources.push(source);
        }
        Ok(MergeParticipants { target, sources })
    }

    pub fn all(&self) -> impl Iterator<Item = &Note> {
        std::iter::once(&self.target).chain(&self.sources)
    }
}

/// Refuse a note that is in the trash or was already merged away. Merging into one would bury the
/// text in the trash, and merging a merged source back into its target (A into B, then B into A)
/// would make the two `merged_into` pointers a loop.
fn refuse_trashed_participant(note: &Note, action: &str) -> CoreResult<()> {
    let lifecycle = &note.metadata.lifecycle;
    if lifecycle.merged_into.is_some() {
        return Err(CoreError::InvalidBook(format!(
            "cannot {action} '{}': it was already merged into another note; restore it first",
            note.title
        )));
    }
    if lifecycle.marked_for_deletion_at.is_some() {
        return Err(CoreError::InvalidBook(format!(
            "cannot {action} '{}': it is in the trash; restore it first",
            note.title
        )));
    }
    Ok(())
}

/// A successor re-point planned against the notes as read: the successor's stored copy, the
/// source it follows, and its new prior target.
pub(super) struct PlannedSuccessorRepoint {
    pub successor: Note,
    pub source_id: NoteId,
    pub new_prior: PriorRef,
}

/// Build the preview for merging `request`'s sources into its target. Writes nothing.
pub fn prepare_merge(book: &Book, request: MergeNotesRequest) -> CoreResult<MergeDraft> {
    let participants =
        MergeParticipants::load(book, &request.target_note_id, &request.source_note_ids)?;
    let privacy = strictest_privacy_for_merge(book, &participants.target, &participants.sources)?;
    let category_privacy = category_privacy_flags(book)?;
    let (planned_repoints, _unreadable_note_count) = plan_successor_repoints(book, &participants)?;
    let target = &participants.target;
    let mut categories = target.categories.clone();
    for source in &participants.sources {
        for category in &source.categories {
            if !categories.contains(category) {
                categories.push(category.clone());
            }
        }
    }
    let summary = std::iter::once(target)
        .chain(&participants.sources)
        .map(|note| note.summary.clone())
        .find(|summary| !summary.trim().is_empty())
        .unwrap_or_default();
    Ok(MergeDraft {
        target_note_id: target.id.as_str().to_string(),
        source_note_ids: participants
            .sources
            .iter()
            .map(|source| source.id.as_str().to_string())
            .collect(),
        title: target.title.clone(),
        summary,
        body: merged_draft_body(&participants),
        categories,
        privacy,
        base_content_hashes: participants
            .all()
            .map(|note| (note.id.as_str().to_string(), merge_content_hash(note)))
            .collect(),
        successor_repoints: planned_repoints
            .iter()
            .map(|planned| {
                let successor = &planned.successor;
                let title_withheld = successor_title_is_withheld(&category_privacy, successor);
                SuccessorRepoint {
                    note_id: successor.id.as_str().to_string(),
                    note_title: if title_withheld {
                        String::new()
                    } else {
                        successor.title.clone()
                    },
                    title_withheld,
                    hidden_by_categories: category_privacy.categories_hiding_note(successor),
                    source_note_id: planned.source_id.as_str().to_string(),
                    new_prior: planned.new_prior.clone(),
                }
            })
            .collect(),
    })
}

/// Whether a successor's title must stay out of the preview: the same notes the default search
/// gate keeps private (own or category-derived hidden / search exclusion), plus PIN-locked ones.
fn successor_title_is_withheld(category_privacy: &CategoryPrivacyFlags, successor: &Note) -> bool {
    let lifecycle = &successor.metadata.lifecycle;
    successor.is_pin_locked()
        || lifecycle.hidden
        || lifecycle.exclude_from_search
        || category_privacy.hides_note(successor)
        || category_privacy.excludes_note_from_search(successor)
}

/// The target's body, then each source as its title (bold, so the outline is unchanged) and body,
/// separated by thematic breaks. Source titles are kept because the sources are trashed: the
/// title is often the only place a short note's subject is written down.
fn merged_draft_body(participants: &MergeParticipants) -> String {
    let mut sections = Vec::new();
    let target_body = participants.target.body.trim();
    if !target_body.is_empty() {
        sections.push(target_body.to_string());
    }
    for source in &participants.sources {
        let title = source.title.trim();
        let body = source.body.trim();
        let section = match (title.is_empty(), body.is_empty()) {
            (true, true) => continue,
            (false, true) => format!("**{title}**"),
            (true, false) => body.to_string(),
            (false, false) => format!("**{title}**\n\n{body}"),
        };
        sections.push(section);
    }
    sections.join(MERGED_SECTION_SEPARATOR)
}

/// The fingerprint a draft records for each participant: the text fields a merge moves (title,
/// summary, body, categories, location). Privacy flags and the prior are left out because commit
/// recomputes both from the notes as they are then.
pub(super) fn merge_content_hash(note: &Note) -> String {
    let categories = note.categories.join("\n");
    sha256_hex_of_parts(&[
        &note.title,
        &note.summary,
        &note.body,
        &categories,
        note.location.as_deref().unwrap_or(""),
    ])
}

/// Every note (the target included) whose prior is one of the sources, with the prior it takes
/// once the sources are trashed ([`sort::bridged_prior_for_removed`]). A chain of sources that
/// ends unsorted or loops, or that would leave a note following itself, plans nothing: that note
/// keeps pointing at the trashed source and the render bridging treats it as today. Also returns
/// how many note files could not be read (any of them that followed a source is not moved).
pub(super) fn plan_successor_repoints(
    book: &Book,
    participants: &MergeParticipants,
) -> CoreResult<(Vec<PlannedSuccessorRepoint>, usize)> {
    let sources_by_ulid: HashMap<&str, &Note> = participants
        .sources
        .iter()
        .map(|source| (source.id.ulid(), source))
        .collect();
    let all_notes = book.store.read_all_notes()?;
    // Read right after the scan above, which refreshed it.
    let unreadable_note_count = book.store.unreadable_note_file_count();
    let mut planned = Vec::new();
    for note in all_notes {
        if sources_by_ulid.contains_key(note.id.ulid()) {
            continue;
        }
        let Some(PriorRef::Note(source_id)) = note.prior.as_ref().map(|edge| &edge.target) else {
            continue;
        };
        if !sources_by_ulid.contains_key(source_id.ulid()) {
            continue;
        }
        let source_id = source_id.clone();
        let Some(new_prior) = sort::bridged_prior_for_removed(&source_id, &sources_by_ulid) else {
            continue;
        };
        if matches!(&new_prior, PriorRef::Note(id) if id.same_identity(&note.id)) {
            continue;
        }
        planned.push(PlannedSuccessorRepoint {
            successor: note,
            source_id,
            new_prior,
        });
    }
    Ok((planned, unreadable_note_count))
}

/// The requested sources in request order, each once, without the target. Compared by ULID so a
/// stale slug for the same note (or for the target) cannot append a body twice.
pub(crate) fn distinct_source_ids(
    target_id: &NoteId,
    source_ids: &[String],
) -> CoreResult<Vec<NoteId>> {
    let mut seen_ulids: HashSet<String> = HashSet::from([target_id.ulid().to_string()]);
    let mut distinct = Vec::new();
    for source_id in source_ids {
        let source_id = NoteId::parse(source_id)?;
        if seen_ulids.insert(source_id.ulid().to_string()) {
            distinct.push(source_id);
        }
    }
    Ok(distinct)
}
