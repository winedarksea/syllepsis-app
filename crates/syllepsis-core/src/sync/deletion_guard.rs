//! Mass-deletion guards: a pass that would delete most of one side (or anything at all to match an
//! empty other side) is refused before any file is touched, and the refusal names exactly what
//! would have been deleted where, so the user can confirm or keep the files.
//!
//! Both directions are guarded with the same limits ([`SyncMassDeletionGuardConfig`]):
//! - **Local** (`DeleteLocal`): the remote no longer lists files this device synced — usually an
//!   unmounted drive, a signed-out client, or sync re-pointed at another folder.
//! - **Remote** (`DeleteRemote`): this device no longer has files it synced — usually a vanished
//!   or evicted local notes folder. The planner would otherwise delete every quiet remote note.
//!
//! A refusal is bound to its destination by [`MassDeletionRefusal::refusal_fingerprint`]: a
//! confirmation ([`DeletionOverride::PropagateConfirmedDeletions`]) lifts the guard only when the
//! pass recomputes a refusal with the same fingerprint, so a confirmation never applies to another
//! book, provider, remote folder, direction or deletion set.

use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::SyncMassDeletionGuardConfig;
use crate::error::{CoreError, CoreResult};
use crate::sync::plan::SyncAction;

/// Which side a refused pass would have deleted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

/// Why the guard refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MassDeletionReason {
    /// The side being matched lists no syncable files at all (indistinguishable from an unmounted
    /// or wrong folder), yet the pass would delete on the other side.
    OppositeSideEmpty,
    /// The pass would delete more than the configured count and fraction of the side.
    ExceedsDeletionLimit,
}

impl MassDeletionReason {
    fn canonical_name(self) -> &'static str {
        match self {
            MassDeletionReason::OppositeSideEmpty => "opposite_side_empty",
            MassDeletionReason::ExceedsDeletionLimit => "exceeds_deletion_limit",
        }
    }
}

/// Everything a refused pass would have deleted, and where. Carried by
/// [`CoreError::MassDeletionRefused`] to the UI, which asks the user to confirm or keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MassDeletionRefusal {
    pub book_id: String,
    /// The provider id (`local_folder`, `google_drive`, ...), which also names the sync state.
    pub provider: String,
    /// The remote folder the pass ran against, as the provider resolved it.
    pub resolved_remote_root: String,
    pub direction: MassDeletionDirection,
    pub reason: MassDeletionReason,
    /// Book-relative paths the pass would have deleted, sorted.
    pub paths: Vec<String>,
    pub deletion_count: usize,
    /// Syncable files present on the side being deleted from.
    pub syncable_file_count: usize,
    /// Lowercase hex SHA-256 over every field above; see [`refusal_fingerprint`].
    pub refusal_fingerprint: String,
}

impl fmt::Display for MassDeletionRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.deletion_count;
        let total = self.syncable_file_count;
        match (self.direction, self.reason) {
            (MassDeletionDirection::Local, MassDeletionReason::OppositeSideEmpty) => write!(
                f,
                "the sync remote is empty but this device synced with it before; refusing to \
                 delete {count} local file(s) to match it. If the remote folder was unmounted, \
                 signed out or changed, reconnect it; otherwise confirm or keep the files."
            ),
            (MassDeletionDirection::Local, MassDeletionReason::ExceedsDeletionLimit) => write!(
                f,
                "this sync pass would move {count} of {total} local file(s) to the sync trash \
                 because the remote no longer lists them; refusing to delete them. If sync now \
                 points at a different or incomplete folder, point it back at this notebook's \
                 folder; otherwise confirm or keep the files."
            ),
            (MassDeletionDirection::Remote, MassDeletionReason::OppositeSideEmpty) => write!(
                f,
                "this device has no syncable files but synced with the remote before; refusing \
                 to delete {count} remote file(s) to match it. If the notebook folder was moved \
                 or emptied, restore it; otherwise confirm or keep the files."
            ),
            (MassDeletionDirection::Remote, MassDeletionReason::ExceedsDeletionLimit) => write!(
                f,
                "this sync pass would delete {count} of {total} remote file(s) because this \
                 device no longer has them; refusing to delete them. If local notes went missing, \
                 restore them; otherwise confirm or keep the files."
            ),
        }
    }
}

/// How a pass treats deletions the guards would refuse. Sent by the UI when retrying a refused
/// pass against the same destination.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeletionOverride {
    /// Guards apply as usual.
    #[default]
    None,
    /// The user confirmed this exact refusal: its guard is lifted only if this pass recomputes a
    /// refusal with the same fingerprint (same destination, direction and deletion set). Any other
    /// refusal still fails the pass.
    PropagateConfirmedDeletions { refusal_fingerprint: String },
    /// Keep every file this pass would delete by re-creating the missing side: `DeleteLocal`
    /// becomes `Push` and `DeleteRemote` becomes `Pull`. Covers every deletion in the pass, not only
    /// refused ones: nothing is deleted when keeping is what the user asked for.
    KeepFiles,
}

/// Where the pass runs, stamped into every refusal so a confirmation binds to it.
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
/// Local deletions are checked before remote ones (local notes come first), so a pass refused in
/// both directions reports the local refusal; confirming it surfaces the remote one next.
pub fn guard_planned_deletions(
    actions: Vec<SyncAction>,
    counts: &SyncableFileCounts,
    destination: &MassDeletionDestination<'_>,
    guard: &SyncMassDeletionGuardConfig,
    deletion_override: &DeletionOverride,
) -> CoreResult<Vec<SyncAction>> {
    let confirmed_fingerprint = match deletion_override {
        DeletionOverride::KeepFiles => return Ok(keep_every_planned_deletion(actions)),
        DeletionOverride::None => None,
        DeletionOverride::PropagateConfirmedDeletions {
            refusal_fingerprint,
        } => Some(refusal_fingerprint.as_str()),
    };
    for direction in [MassDeletionDirection::Local, MassDeletionDirection::Remote] {
        let Some(refusal) = refusal_for_direction(&actions, direction, counts, destination, guard)
        else {
            continue;
        };
        if confirmed_fingerprint != Some(refusal.refusal_fingerprint.as_str()) {
            return Err(CoreError::MassDeletionRefused(Box::new(refusal)));
        }
    }
    Ok(actions)
}

fn keep_every_planned_deletion(actions: Vec<SyncAction>) -> Vec<SyncAction> {
    actions
        .into_iter()
        .map(|action| match action {
            SyncAction::DeleteLocal(path) => SyncAction::Push(path),
            SyncAction::DeleteRemote(path) => SyncAction::Pull(path),
            other => other,
        })
        .collect()
}

fn refusal_for_direction(
    actions: &[SyncAction],
    direction: MassDeletionDirection,
    counts: &SyncableFileCounts,
    destination: &MassDeletionDestination<'_>,
    guard: &SyncMassDeletionGuardConfig,
) -> Option<MassDeletionRefusal> {
    let mut paths: Vec<String> = actions
        .iter()
        .filter_map(|action| match (direction, action) {
            (MassDeletionDirection::Local, SyncAction::DeleteLocal(path))
            | (MassDeletionDirection::Remote, SyncAction::DeleteRemote(path)) => Some(path.clone()),
            _ => None,
        })
        .collect();
    let (deleted_side_count, opposite_side_count) = match direction {
        MassDeletionDirection::Local => (counts.local, counts.remote),
        MassDeletionDirection::Remote => (counts.remote, counts.local),
    };
    let reason =
        deletion_refusal_reason(paths.len(), deleted_side_count, opposite_side_count, guard)?;
    paths.sort();
    let mut refusal = MassDeletionRefusal {
        book_id: destination.book_id.to_string(),
        provider: destination.provider.to_string(),
        resolved_remote_root: destination.resolved_remote_root.to_string(),
        direction,
        reason,
        deletion_count: paths.len(),
        paths,
        syncable_file_count: deleted_side_count,
        refusal_fingerprint: String::new(),
    };
    refusal.refusal_fingerprint = refusal_fingerprint(&refusal);
    Some(refusal)
}

/// Why `deletion_count` deletions out of `deleted_side_count` files must be refused, if they must.
///
/// An empty opposite side refuses any deletion: deleting *every* file is rare enough to deserve a
/// manual step. Otherwise a threshold, not a heuristic fix-up: nothing is touched, the user is told.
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
    if deletion_count <= guard.deletions_always_allowed_per_pass {
        return None;
    }
    let allowed_by_fraction = guard.max_deletion_fraction_per_pass * deleted_side_count as f64;
    ((deletion_count as f64) > allowed_by_fraction)
        .then_some(MassDeletionReason::ExceedsDeletionLimit)
}

/// Domain tag hashed first, so this fingerprint never collides with another SHA-256 use.
const REFUSAL_FINGERPRINT_DOMAIN: &str = "syllepsis.mass-deletion-refusal.v1";

/// SHA-256 (lowercase hex) over the refusal's fields in a canonical encoding.
///
/// Each item is framed as its UTF-8 byte length (u64, big-endian) followed by its bytes, in this
/// order: the domain tag, `book_id`, `provider`, `resolved_remote_root`, `direction` and `reason`
/// (their snake_case names), `deletion_count` and `syncable_file_count` (decimal), the number of
/// paths (decimal), then each path in sorted order. Length framing keeps field boundaries
/// unambiguous, so no two different refusals share an encoding. `refusal_fingerprint` itself is
/// not hashed.
pub fn refusal_fingerprint(refusal: &MassDeletionRefusal) -> String {
    let mut sorted_paths: Vec<&str> = refusal.paths.iter().map(String::as_str).collect();
    sorted_paths.sort_unstable();
    let deletion_count = refusal.deletion_count.to_string();
    let syncable_file_count = refusal.syncable_file_count.to_string();
    let path_count = sorted_paths.len().to_string();
    let mut hasher = Sha256::new();
    let mut frame = |item: &str| {
        hasher.update((item.len() as u64).to_be_bytes());
        hasher.update(item.as_bytes());
    };
    for item in [
        REFUSAL_FINGERPRINT_DOMAIN,
        &refusal.book_id,
        &refusal.provider,
        &refusal.resolved_remote_root,
        refusal.direction.canonical_name(),
        refusal.reason.canonical_name(),
        &deletion_count,
        &syncable_file_count,
        &path_count,
    ] {
        frame(item);
    }
    for path in sorted_paths {
        frame(path);
    }
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
#[path = "deletion_guard_tests.rs"]
mod tests;
