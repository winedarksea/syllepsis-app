//! Cloud sync index: per-device fragments that let a [`SyncProvider`](super::provider::SyncProvider)
//! learn every remote file's revision **without downloading the file**.
//!
//! The naive `list()` hashes the bytes of every remote file each pass, so a quiet sync still pulls
//! the whole book down. To avoid that, each device writes a small JSON fragment under
//! [`CLOUD_INDEX_DIR`] recording, for each path, the revision it last synced and the fingerprint
//! the remote reported for it. Because every device writes **only its own**
//! `index-{author}-{actor}.json`, there are no overwrite races; readers
//! [`merge`](CloudIndex::merge) all fragments into one view.
//!
//! A fragment is a claim, not the truth: it goes stale when a tool outside Syllepsis edits a file,
//! when a publish fails, or when clock skew makes an old entry win the `updated_at` merge. So an
//! entry's revision is used only while the listing reports exactly the fingerprint recorded with
//! it; anything else is downloaded and hashed (see [`build_remote_entries`]). Fragments that
//! cannot be read are reported, never silently dropped, and only cost downloads.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::CoreResult;
use crate::sync::provider::{
    RemoteEntry, RemoteFingerprint, RemoteListing, RemoteListingRequest, RemoteRevision,
};
use crate::sync::state::SyncState;

/// Directory (book-relative) holding the per-device index fragments. The only non-markdown thing the
/// sync optimization writes to the cloud; excluded from the syncable set everywhere.
pub const CLOUD_INDEX_DIR: &str = "_sync_index";

/// Schema version stamped into every fragment. Version 2 added the per-entry fingerprint; a
/// fragment of any other version is reported as unreadable.
pub const CLOUD_INDEX_SCHEMA_VERSION: u32 = 2;

/// One device's contribution to the cloud index: what it last synced for each path.
/// Stored at `_sync_index/index-{author}-{actor}.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudIndexFragment {
    pub schema_version: u32,
    pub book_id: String,
    /// Device id (the existing [`actor_id_for`](super::actor_id_for)).
    pub actor: String,
    /// Who owns this device/fragment; attributes a change to a person, not just a device. Falls back
    /// to `actor` when unset so single-user use needs no setup.
    pub author: String,
    pub updated_at: DateTime<Utc>,
    /// Book-relative path → entry.
    pub entries: BTreeMap<String, IndexEntry>,
}

impl CloudIndexFragment {
    /// Build a fragment for the current instant from already-computed `entries`.
    pub fn new(
        book_id: impl Into<String>,
        actor: impl Into<String>,
        author: impl Into<String>,
        entries: BTreeMap<String, IndexEntry>,
    ) -> CloudIndexFragment {
        CloudIndexFragment {
            schema_version: CLOUD_INDEX_SCHEMA_VERSION,
            book_id: book_id.into(),
            actor: actor.into(),
            author: author.into(),
            updated_at: Utc::now(),
            entries,
        }
    }
}

/// What one device knows about one path: its revision and whether it has been deleted (a tombstone,
/// so deletes propagate even though the file is absent).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexEntry {
    /// `== content_revision(bytes)`.
    pub revision: String,
    /// What the remote reported for the file holding `revision`. The revision is trusted only
    /// while a listing reports this exact fingerprint.
    pub remote_fingerprint: RemoteFingerprint,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
}

/// A merged entry: the winning [`IndexEntry`] plus the author/actor of the fragment it came from, so
/// origin survives the merge with zero per-entry storage cost (author is stored once per fragment).
#[derive(Debug, Clone)]
pub struct MergedEntry {
    pub entry: IndexEntry,
    pub author: String,
    pub actor: String,
}

/// The merged view of every device's fragments: per path, the latest known entry.
#[derive(Debug, Clone, Default)]
pub struct CloudIndex {
    pub entries: BTreeMap<String, MergedEntry>,
}

impl CloudIndex {
    /// Merge fragments into one view. Per path the winner is the entry with the greatest
    /// `updated_at` (ties broken by the `revision` string for determinism), tagged with that
    /// fragment's author/actor. A winning tombstone is kept so callers can treat the path as absent.
    /// Clock skew can make a stale entry win; the fingerprint check in [`build_remote_entries`]
    /// is what keeps such a winner from being trusted.
    pub fn merge(fragments: impl IntoIterator<Item = CloudIndexFragment>) -> CloudIndex {
        let mut entries: BTreeMap<String, MergedEntry> = BTreeMap::new();
        for fragment in fragments {
            for (path, entry) in fragment.entries {
                let wins = match entries.get(&path) {
                    None => true,
                    Some(existing) => {
                        entry.updated_at > existing.entry.updated_at
                            || (entry.updated_at == existing.entry.updated_at
                                && entry.revision > existing.entry.revision)
                    }
                };
                if wins {
                    entries.insert(
                        path,
                        MergedEntry {
                            entry,
                            author: fragment.author.clone(),
                            actor: fragment.actor.clone(),
                        },
                    );
                }
            }
        }
        CloudIndex { entries }
    }

    /// The winning entry for `path` if present and **not** a tombstone.
    pub fn live(&self, path: &str) -> Option<&MergedEntry> {
        self.entries.get(path).filter(|m| !m.entry.deleted)
    }
}

/// True if `path` is inside the cloud index directory (its fragments must never be treated as user
/// files — excluded from the syncable set and from `list()` output).
pub fn is_cloud_index_path(path: &str) -> bool {
    path.split('/').next().unwrap_or("") == CLOUD_INDEX_DIR
}

/// Book-relative path of one device's fragment. `author` is included so two users' devices never
/// collide and origin is visible at the file level; both parts are sanitized for filesystem safety.
pub fn fragment_path(author: &str, actor: &str) -> String {
    format!(
        "{CLOUD_INDEX_DIR}/index-{}-{}.json",
        sanitize_component(author),
        sanitize_component(actor)
    )
}

/// Reduce an arbitrary author/actor string to a filename-safe token (alphanumerics, `-`, `_`),
/// collapsing everything else to `_`. Keeps human-readable display names usable in the filename.
fn sanitize_component(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "unknown".to_string()
    } else {
        cleaned
    }
}

/// One file discovered by a recursive remote listing, before its revision is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedRemoteFile {
    pub path: String,
    pub remote_fingerprint: RemoteFingerprint,
}

/// An index fragment a listing could not use, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct UnreadableIndexFragment {
    pub path: String,
    pub reason: String,
}

/// Parse a fragment downloaded from `path`, refusing another schema version or another book's
/// fragment (a copied or re-pointed folder) as unreadable.
pub fn parse_index_fragment(
    path: &str,
    downloaded: CoreResult<Vec<u8>>,
    expected_book_id: &str,
) -> Result<CloudIndexFragment, UnreadableIndexFragment> {
    let unreadable = |reason: String| UnreadableIndexFragment {
        path: path.to_string(),
        reason,
    };
    let bytes = downloaded.map_err(|error| unreadable(format!("download failed: {error}")))?;
    let fragment: CloudIndexFragment = serde_json::from_slice(&bytes).map_err(|error| {
        unreadable(format!(
            "not a schema-{CLOUD_INDEX_SCHEMA_VERSION} index fragment: {error}"
        ))
    })?;
    if fragment.schema_version != CLOUD_INDEX_SCHEMA_VERSION {
        return Err(unreadable(format!(
            "schema version {} (expected {CLOUD_INDEX_SCHEMA_VERSION})",
            fragment.schema_version
        )));
    }
    if fragment.book_id != expected_book_id {
        return Err(unreadable(format!(
            "belongs to book {:?}, not {expected_book_id:?}",
            fragment.book_id
        )));
    }
    Ok(fragment)
}

/// Build a whole [`RemoteListing`] from a recursive listing: read every index fragment with
/// `download_fragment` (failures are reported and logged), then price each user file with
/// [`build_remote_entries`], hashing through `hash_remote_file` only what cannot be trusted.
pub fn build_remote_listing(
    files: impl IntoIterator<Item = ListedRemoteFile>,
    request: &RemoteListingRequest,
    mut download_fragment: impl FnMut(&str) -> CoreResult<Vec<u8>>,
    hash_remote_file: impl FnMut(&str) -> CoreResult<RemoteRevision>,
) -> CoreResult<RemoteListing> {
    let mut user_files = Vec::new();
    let mut fragments = Vec::new();
    let mut unreadable_index_fragments = Vec::new();
    for file in files {
        if !request.include_embedding_sidecars && crate::sync::is_embedding_sidecar(&file.path) {
            continue;
        }
        if !is_cloud_index_path(&file.path) {
            user_files.push(file);
            continue;
        }
        if !file.path.ends_with(".json") {
            continue;
        }
        match parse_index_fragment(&file.path, download_fragment(&file.path), request.book_id) {
            Ok(fragment) => fragments.push(fragment),
            Err(unreadable) => {
                tracing::warn!(
                    path = %unreadable.path,
                    reason = %unreadable.reason,
                    "skipping an unreadable cloud-index fragment"
                );
                unreadable_index_fragments.push(unreadable);
            }
        }
    }
    let index = CloudIndex::merge(fragments);
    Ok(RemoteListing {
        entries: build_remote_entries(user_files, &index, request.synced_state, hash_remote_file)?,
        unreadable_index_fragments,
        skipped_paths: Vec::new(),
    })
}

/// Build the [`RemoteEntry`] list the engine consumes from a recursive listing.
///
/// A listed file's revision is taken without a download only when the listed fingerprint
/// identifies a stored version (see [`RemoteFingerprint::identifies_stored_version`]) and equals
/// the fingerprint recorded with that revision — first in this device's own `synced_state`, then
/// in the merged index. Everything else (unindexed, tombstoned, stale, written by an outside
/// tool) goes through `hash_remote_file`.
pub fn build_remote_entries<F>(
    listed: impl IntoIterator<Item = ListedRemoteFile>,
    index: &CloudIndex,
    synced_state: &SyncState,
    mut hash_remote_file: F,
) -> CoreResult<Vec<RemoteEntry>>
where
    F: FnMut(&str) -> CoreResult<RemoteRevision>,
{
    let mut out = Vec::new();
    for file in listed {
        if is_cloud_index_path(&file.path) {
            continue;
        }
        let revision = match trusted_revision(&file, index, synced_state) {
            Some(revision) => revision,
            None => hash_remote_file(&file.path)?,
        };
        out.push(RemoteEntry {
            path: file.path,
            revision,
            remote_fingerprint: file.remote_fingerprint,
        });
    }
    Ok(out)
}

fn trusted_revision(
    file: &ListedRemoteFile,
    index: &CloudIndex,
    synced_state: &SyncState,
) -> Option<RemoteRevision> {
    if !file.remote_fingerprint.identifies_stored_version()
        || synced_state.distrusts_listing(&file.path, &file.remote_fingerprint)
    {
        return None;
    }
    let from_state = synced_state
        .get(&file.path)
        .filter(|synced| synced.remote_fingerprint.as_ref() == Some(&file.remote_fingerprint));
    if let Some(synced) = from_state {
        return Some(synced.remote_revision.clone());
    }
    index
        .live(&file.path)
        .filter(|merged| merged.entry.remote_fingerprint == file.remote_fingerprint)
        .map(|merged| merged.entry.revision.clone())
}

#[cfg(test)]
#[path = "cloud_index_tests.rs"]
mod tests;
