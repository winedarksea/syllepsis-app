//! Mass-deletion guards: a pass that would delete most of one side (or anything at all to match an
//! empty other side) is refused before it applies any action, and the refusal names every
//! deletion the pass planned on both sides, so the user can confirm or keep exactly that set.
//!
//! Both directions are guarded with the same limits ([`SyncMassDeletionGuardConfig`]):
//! - **Local** (`DeleteLocal`): the remote no longer lists files this device synced — usually an
//!   unmounted drive, a signed-out client, or sync re-pointed at another folder.
//! - **Remote** (`DeleteRemote`): this device no longer has files it synced — usually a vanished
//!   or evicted local notes folder. The planner would otherwise delete every quiet remote note.
//!
//! A refusal covers the pass's **whole** deletion set, not only the side that tripped a guard:
//! small deletions on the other side are listed too, so an answer never applies deletions (or
//! keeps files) the user was not shown. It is bound to its destination and set by
//! [`MassDeletionRefusal::refusal_fingerprint`]; both answers carry it and apply only when the
//! pass recomputes a refusal with the same fingerprint. Any other set is refused again — even one
//! now within the ordinary limits ([`MassDeletionReason::DeletionSetChangedSinceAnswer`]): a user
//! who chose Keep must not lose the remaining files because the set shrank under the limit.
//!
//! What a refused pass may already have done: the guard runs after the engine's sidecar reconcile
//! (step 2 of [`SyncEngine::sync`](crate::sync::SyncEngine::sync)), which folds each note's body
//! into its local CRDT sidecar — writing, rebuilding or adopting the remote copy of that derived
//! file — and moves an unreadable local sidecar to the sync trash before replacing it. A folder
//! remote may also refresh its revision cache. No note, attachment or remote file is written or
//! deleted, and the sync state is not saved.
//!
//! What a confirmed or ordinary pass does beyond the listed paths: deleting a note also deletes
//! its CRDT sidecar (`_crdt/...`) on both sides, since sidecars ride along with their note and are
//! never listed separately. Embedding records (`_embeddings/`) are neither guarded nor counted:
//! they are regenerable, and the engine applies their deletions outside this guard (see
//! `sync/engine/embedding_scope.rs`). Independently of this guard, lock-state conflict resolution (a note
//! PIN-locked on one side and edited on the other) can move a local note to the sync trash.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::SyncMassDeletionGuardConfig;
use crate::error::{CoreError, CoreResult};
use crate::sync::plan::SyncAction;

/// A side a pass deletes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum MassDeletionDirection {
    /// Local files the remote no longer lists.
    Local,
    /// Remote files this device no longer has.
    Remote,
}

impl MassDeletionDirection {
    fn canonical_name(self) -> &'static str {
        match self {
            MassDeletionDirection::Local => "local",
            MassDeletionDirection::Remote => "remote",
        }
    }
}

/// Why the guard refused one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum MassDeletionReason {
    /// The side being matched lists no syncable files at all (indistinguishable from an unmounted
    /// or wrong folder), yet the pass would delete on the other side.
    OppositeSideEmpty,
    /// The pass would delete more of the side than the configured limits allow.
    ExceedsDeletionLimit,
    /// The pass answers an earlier refusal, but its deletion set differs from the answered one
    /// (even if it is now within the limits), so the user confirms the current set again.
    DeletionSetChangedSinceAnswer,
}

impl MassDeletionReason {
    fn canonical_name(self) -> &'static str {
        match self {
            MassDeletionReason::OppositeSideEmpty => "opposite_side_empty",
            MassDeletionReason::ExceedsDeletionLimit => "exceeds_deletion_limit",
            MassDeletionReason::DeletionSetChangedSinceAnswer => {
                "deletion_set_changed_since_answer"
            }
        }
    }
}

/// One direction that tripped a guard, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct RefusedDeletionDirection {
    pub direction: MassDeletionDirection,
    pub reason: MassDeletionReason,
}

/// Every deletion a refused pass planned, on both sides, and where. Carried by
/// [`CoreError::MassDeletionRefused`] to the UI, which asks the user to confirm or keep the set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct MassDeletionRefusal {
    pub book_id: String,
    /// The provider id (`local_folder`, `google_drive`, ...), which also names the sync state.
    pub provider: String,
    /// The remote folder the pass ran against, as the provider resolved (and normalized) it.
    pub resolved_remote_root: String,
    /// The side(s) that tripped a guard, sorted (local first). Never empty.
    pub refused_directions: Vec<RefusedDeletionDirection>,
    /// Book-relative paths the pass would delete on this device, sorted.
    pub local_deletion_paths: Vec<String>,
    /// Book-relative paths the pass would delete on the remote, sorted.
    pub remote_deletion_paths: Vec<String>,
    pub local_deletion_count: usize,
    pub remote_deletion_count: usize,
    /// Syncable files present on this device when the pass planned.
    pub local_syncable_file_count: usize,
    /// Syncable files the remote listed when the pass planned.
    pub remote_syncable_file_count: usize,
    /// Lowercase hex SHA-256 over every field above; see [`refusal_fingerprint`].
    pub refusal_fingerprint: String,
}

impl fmt::Display for MassDeletionRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, refused) in self.refused_directions.iter().enumerate() {
            if index > 0 {
                f.write_str(" Also, ")?;
            }
            match (refused.direction, refused.reason) {
                (MassDeletionDirection::Local, MassDeletionReason::OppositeSideEmpty) => write!(
                    f,
                    "the sync remote is empty but this device synced with it before; refusing to \
                     delete {} local file(s) to match it.",
                    self.local_deletion_count
                )?,
                (MassDeletionDirection::Local, MassDeletionReason::ExceedsDeletionLimit) => write!(
                    f,
                    "this sync pass would move {} of {} local file(s) to the sync trash because \
                     the remote no longer lists them; refusing to delete them.",
                    self.local_deletion_count, self.local_syncable_file_count
                )?,
                (MassDeletionDirection::Remote, MassDeletionReason::OppositeSideEmpty) => write!(
                    f,
                    "this device has no syncable files but synced with the remote before; \
                     refusing to delete {} remote file(s) to match it.",
                    self.remote_deletion_count
                )?,
                (MassDeletionDirection::Remote, MassDeletionReason::ExceedsDeletionLimit) => {
                    write!(
                    f,
                    "this sync pass would delete {} of {} remote file(s) because this device no \
                     longer has them; refusing to delete them.",
                    self.remote_deletion_count, self.remote_syncable_file_count
                )?
                }
                (
                    MassDeletionDirection::Local,
                    MassDeletionReason::DeletionSetChangedSinceAnswer,
                ) => write!(
                    f,
                    "the files this sync pass would move to the sync trash changed since your \
                         last answer; {} local file(s) need confirming again.",
                    self.local_deletion_count
                )?,
                (
                    MassDeletionDirection::Remote,
                    MassDeletionReason::DeletionSetChangedSinceAnswer,
                ) => write!(
                    f,
                    "the remote files this sync pass would delete changed since your last \
                         answer; {} remote file(s) need confirming again.",
                    self.remote_deletion_count
                )?,
            }
        }
        write!(
            f,
            " Nothing was deleted ({} local and {} remote deletion(s) planned). If a folder was \
             unmounted, moved, signed out or changed, restore it; otherwise confirm or keep the \
             files.",
            self.local_deletion_count, self.remote_deletion_count
        )
    }
}

/// How a pass treats a mass-deletion refusal. Sent by the UI when retrying a refused pass against
/// the same destination. Both answers apply only to a pass whose recomputed refusal has the same
/// fingerprint (same destination and whole deletion set); any other pass is refused again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum DeletionOverride {
    /// Guards apply as usual.
    #[default]
    None,
    /// The user confirmed this exact refusal: every deletion it lists, on both sides, is applied.
    PropagateConfirmedDeletions { refusal_fingerprint: String },
    /// Keep every file this exact refusal lists by re-creating the missing side: `DeleteLocal`
    /// becomes `Push` and `DeleteRemote` becomes `Pull`.
    KeepFiles { refusal_fingerprint: String },
}

impl DeletionOverride {
    fn answered_fingerprint(&self) -> Option<&str> {
        match self {
            DeletionOverride::None => None,
            DeletionOverride::PropagateConfirmedDeletions {
                refusal_fingerprint,
            }
            | DeletionOverride::KeepFiles {
                refusal_fingerprint,
            } => Some(refusal_fingerprint),
        }
    }
}

/// Where the pass runs, stamped into every refusal so an answer binds to it.
pub struct MassDeletionDestination<'a> {
    pub book_id: &'a str,
    pub provider: &'a str,
    pub resolved_remote_root: &'a str,
}

/// Syncable file counts on both sides of the pass.
pub struct SyncableFileCounts {
    pub local: usize,
    pub remote: usize,
}

/// Apply the guards and `deletion_override` to the planned `actions`.
///
/// Without an answer, a pass whose deletions trip no guard runs as planned. With an answer, every
/// non-empty deletion set must match the answered fingerprint: one that tripped no guard is still
/// refused (as [`MassDeletionReason::DeletionSetChangedSinceAnswer`]) unless it is the very set
/// answered, so Keep never turns into deleting what is left. An empty set runs.
pub fn guard_planned_deletions(
    actions: Vec<SyncAction>,
    counts: &SyncableFileCounts,
    destination: &MassDeletionDestination<'_>,
    guard: &SyncMassDeletionGuardConfig,
    deletion_override: &DeletionOverride,
) -> CoreResult<Vec<SyncAction>> {
    let answered_fingerprint = deletion_override.answered_fingerprint();
    // Without a book id the fingerprint cannot tell two books apart, so an answer could be
    // replayed against another one.
    if answered_fingerprint.is_some() && destination.book_id.is_empty() {
        return Err(CoreError::Sync(
            "a mass-deletion answer was sent for a sync pass without a notebook id; refusing it"
                .into(),
        ));
    }
    let deletions = PlannedDeletionPaths::of(&actions);
    let mut refused_directions = directions_tripping_a_guard(&deletions, counts, guard);
    if refused_directions.is_empty() {
        if answered_fingerprint.is_none() {
            return Ok(actions);
        }
        refused_directions = deletions
            .non_empty_directions()
            .map(|direction| RefusedDeletionDirection {
                direction,
                reason: MassDeletionReason::DeletionSetChangedSinceAnswer,
            })
            .collect();
        if refused_directions.is_empty() {
            return Ok(actions);
        }
    }
    let refusal = stamped_refusal(deletions, refused_directions, counts, destination);
    if answered_fingerprint != Some(refusal.refusal_fingerprint.as_str()) {
        return Err(CoreError::MassDeletionRefused(Box::new(refusal)));
    }
    Ok(match deletion_override {
        DeletionOverride::KeepFiles { .. } => keep_refused_deletions(actions, &refusal),
        DeletionOverride::PropagateConfirmedDeletions { .. } | DeletionOverride::None => actions,
    })
}

/// Turn exactly the refusal's deletions back into copies. The fingerprint matched, so these are
/// every deletion in the pass; matching by path keeps that explicit.
fn keep_refused_deletions(
    actions: Vec<SyncAction>,
    refusal: &MassDeletionRefusal,
) -> Vec<SyncAction> {
    let kept_local: BTreeSet<&str> = refusal
        .local_deletion_paths
        .iter()
        .map(String::as_str)
        .collect();
    let kept_remote: BTreeSet<&str> = refusal
        .remote_deletion_paths
        .iter()
        .map(String::as_str)
        .collect();
    actions
        .into_iter()
        .map(|action| match action {
            SyncAction::DeleteLocal(path) if kept_local.contains(path.as_str()) => {
                SyncAction::Push(path)
            }
            SyncAction::DeleteRemote(path) if kept_remote.contains(path.as_str()) => {
                SyncAction::Pull(path)
            }
            other => other,
        })
        .collect()
}

/// Every deletion a pass planned, per side, sorted.
struct PlannedDeletionPaths {
    local: Vec<String>,
    remote: Vec<String>,
}

impl PlannedDeletionPaths {
    fn of(actions: &[SyncAction]) -> Self {
        let mut local = Vec::new();
        let mut remote = Vec::new();
        for action in actions {
            match action {
                SyncAction::DeleteLocal(path) => local.push(path.clone()),
                SyncAction::DeleteRemote(path) => remote.push(path.clone()),
                _ => {}
            }
        }
        local.sort();
        remote.sort();
        PlannedDeletionPaths { local, remote }
    }

    fn non_empty_directions(&self) -> impl Iterator<Item = MassDeletionDirection> + '_ {
        [
            (MassDeletionDirection::Local, &self.local),
            (MassDeletionDirection::Remote, &self.remote),
        ]
        .into_iter()
        .filter(|(_, paths)| !paths.is_empty())
        .map(|(direction, _)| direction)
    }
}

/// The directions whose deletions trip a guard (local first).
fn directions_tripping_a_guard(
    deletions: &PlannedDeletionPaths,
    counts: &SyncableFileCounts,
    guard: &SyncMassDeletionGuardConfig,
) -> Vec<RefusedDeletionDirection> {
    let sides = [
        (
            MassDeletionDirection::Local,
            deletions.local.len(),
            counts.local,
            counts.remote,
        ),
        (
            MassDeletionDirection::Remote,
            deletions.remote.len(),
            counts.remote,
            counts.local,
        ),
    ];
    sides
        .into_iter()
        .filter_map(|(direction, deletion_count, deleted_side, opposite_side)| {
            deletion_refusal_reason(deletion_count, deleted_side, opposite_side, guard)
                .map(|reason| RefusedDeletionDirection { direction, reason })
        })
        .collect()
}

/// The refusal for this pass's whole deletion set, stamped with its fingerprint.
fn stamped_refusal(
    deletions: PlannedDeletionPaths,
    refused_directions: Vec<RefusedDeletionDirection>,
    counts: &SyncableFileCounts,
    destination: &MassDeletionDestination<'_>,
) -> MassDeletionRefusal {
    let mut refusal = MassDeletionRefusal {
        book_id: destination.book_id.to_string(),
        provider: destination.provider.to_string(),
        resolved_remote_root: destination.resolved_remote_root.to_string(),
        refused_directions,
        local_deletion_count: deletions.local.len(),
        remote_deletion_count: deletions.remote.len(),
        local_deletion_paths: deletions.local,
        remote_deletion_paths: deletions.remote,
        local_syncable_file_count: counts.local,
        remote_syncable_file_count: counts.remote,
        refusal_fingerprint: String::new(),
    };
    refusal.refusal_fingerprint = refusal_fingerprint(&refusal);
    refusal
}

/// Why `deletion_count` deletions out of `deleted_side_count` files must be refused, if they must.
///
/// An empty opposite side refuses any deletion: deleting *every* file is rare enough to deserve a
/// manual step. Otherwise deletions above `floor(fraction × side)` are refused, unless they are
/// within the always-allowed count *and* at least that many files survive: ordinary deletes in a
/// book with a lower fraction pass, while a tiny book never loses most of itself unasked (3 notes,
/// 2 deleted, is refused). A threshold, not a fix-up: the user is told.
fn deletion_refusal_reason(
    deletion_count: usize,
    deleted_side_count: usize,
    opposite_side_count: usize,
    guard: &SyncMassDeletionGuardConfig,
) -> Option<MassDeletionReason> {
    if deletion_count == 0 {
        return None;
    }
    if opposite_side_count == 0 {
        return Some(MassDeletionReason::OppositeSideEmpty);
    }
    let allowed_by_fraction =
        (guard.max_deletion_fraction_per_pass * deleted_side_count as f64).floor() as usize;
    if deletion_count <= allowed_by_fraction {
        return None;
    }
    let always_allowed = guard.deletions_always_allowed_per_pass;
    let surviving_files = deleted_side_count.saturating_sub(deletion_count);
    let within_always_allowed =
        deletion_count <= always_allowed && surviving_files >= always_allowed;
    (!within_always_allowed).then_some(MassDeletionReason::ExceedsDeletionLimit)
}

/// Domain tag hashed first, so this fingerprint never collides with another SHA-256 use. v2: the
/// refusal covers both sides' deletion sets.
const REFUSAL_FINGERPRINT_DOMAIN: &str = "syllepsis.mass-deletion-refusal.v2";

/// SHA-256 (lowercase hex) over the refusal's fields in a canonical encoding.
///
/// Each item is framed as its UTF-8 byte length (u64, big-endian) followed by its bytes, in this
/// order: the domain tag, `book_id`, `provider`, `resolved_remote_root`; the number of refused
/// directions (decimal), then each as its direction and reason snake_case names, sorted by
/// direction; `local_syncable_file_count` and `remote_syncable_file_count` (decimal); then for
/// the local side and then the remote side: its deletion count field, the number of paths
/// (decimal) and each path in sorted order. Length framing keeps field boundaries unambiguous,
/// so no two different refusals share an encoding. `refusal_fingerprint` itself is not hashed.
pub fn refusal_fingerprint(refusal: &MassDeletionRefusal) -> String {
    let mut hasher = Sha256::new();
    let mut frame = |item: &str| {
        hasher.update((item.len() as u64).to_be_bytes());
        hasher.update(item.as_bytes());
    };
    frame(REFUSAL_FINGERPRINT_DOMAIN);
    frame(&refusal.book_id);
    frame(&refusal.provider);
    frame(&refusal.resolved_remote_root);
    let mut refused_directions = refusal.refused_directions.clone();
    refused_directions.sort_by_key(|refused| refused.direction);
    frame(&refused_directions.len().to_string());
    for refused in &refused_directions {
        frame(refused.direction.canonical_name());
        frame(refused.reason.canonical_name());
    }
    frame(&refusal.local_syncable_file_count.to_string());
    frame(&refusal.remote_syncable_file_count.to_string());
    for (deletion_count, paths) in [
        (refusal.local_deletion_count, &refusal.local_deletion_paths),
        (
            refusal.remote_deletion_count,
            &refusal.remote_deletion_paths,
        ),
    ] {
        let mut sorted_paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        sorted_paths.sort_unstable();
        frame(&deletion_count.to_string());
        frame(&sorted_paths.len().to_string());
        for path in sorted_paths {
            frame(path);
        }
    }
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
#[path = "deletion_guard_tests.rs"]
mod tests;
