//! Embedding sidecars (`.svec`) through managed cloud: whole-file exchange, the better-ranked
//! sidecar wins, and sidecars of notes this device no longer has are removed.

use std::collections::{BTreeMap, BTreeSet};

use super::{cloud_path, ManagedCloudReport, ManagedCloudSyncEngine};
use super::{ManagedObjectListDepth, ManagedObjectStore};
use crate::error::CoreResult;
use crate::storage::layout;

impl<S: ManagedObjectStore> ManagedCloudSyncEngine<'_, S> {
    pub(super) fn sync_embedding_sidecars(
        &mut self,
        report: &mut ManagedCloudReport,
    ) -> CoreResult<()> {
        let local_dir = layout::embeddings_dir(&self.book.root);
        std::fs::create_dir_all(&local_dir)?;
        // Includes notes that fail to parse: their embeddings are not orphans.
        let local_note_ulids = self
            .book
            .store
            .indexed_note_ids_including_unparseable()
            .iter()
            .map(|id| id.ulid().to_string())
            .collect::<BTreeSet<_>>();
        let remote_prefix = cloud_path(self.book.metadata.book_id.as_str(), "embeddings/");
        let remote_entries = self
            .store
            .list(&remote_prefix, ManagedObjectListDepth::ImmediateChildren)?;
        let mut remote_by_name = remote_entries
            .into_iter()
            .filter_map(|entry| {
                entry
                    .path
                    .strip_prefix(&remote_prefix)
                    .map(|name| (name.to_string(), entry.path.clone()))
            })
            .collect::<BTreeMap<_, _>>();

        for entry in std::fs::read_dir(&local_dir)? {
            let path = entry?.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("svec") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let ulid = name.strip_suffix(".svec").unwrap_or(name);
            if !local_note_ulids.contains(ulid) {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            let local_bytes = std::fs::read(&path)?;
            let remote_path = remote_by_name.remove(name);
            match remote_path {
                None => {
                    let destination = format!("{remote_prefix}{name}");
                    self.store.put(&destination, &local_bytes)?;
                    report.uploaded_embeddings.push(destination);
                }
                Some(remote_path) => {
                    let remote_bytes = self.store.get(&remote_path)?;
                    let local_rank =
                        crate::embeddings::sidecar_preference_rank(self.book, &local_bytes);
                    let remote_rank =
                        crate::embeddings::sidecar_preference_rank(self.book, &remote_bytes);
                    if local_rank > remote_rank {
                        self.store.put(&remote_path, &local_bytes)?;
                        report.uploaded_embeddings.push(remote_path);
                    } else if remote_rank > local_rank {
                        if let Some(remote) = decodable_remote(&remote_path, &remote_bytes) {
                            crate::embeddings::write_sidecar_atomic(&path, &remote)?;
                            report.downloaded_embeddings.push(remote_path);
                        }
                    }
                }
            }
        }

        for (name, remote_path) in remote_by_name {
            let ulid = name.strip_suffix(".svec").unwrap_or(&name);
            if !local_note_ulids.contains(ulid) {
                self.store.delete(&remote_path)?;
                continue;
            }
            let remote_bytes = self.store.get(&remote_path)?;
            if let Some(remote) = decodable_remote(&remote_path, &remote_bytes) {
                crate::embeddings::write_sidecar_atomic(&local_dir.join(name), &remote)?;
                report.downloaded_embeddings.push(remote_path);
            }
        }
        Ok(())
    }
}

/// A remote sidecar worth adopting. An undecodable one (corrupt, or a retired schema from an
/// older app version) is skipped rather than failing the whole sync: the note re-embeds locally.
fn decodable_remote(
    remote_path: &str,
    remote_bytes: &[u8],
) -> Option<crate::embeddings::NoteEmbeddingSidecar> {
    match crate::embeddings::sidecar::decode(remote_bytes) {
        Ok(sidecar) => Some(sidecar),
        Err(error) => {
            if !crate::embeddings::sidecar::is_retired_schema_error(&error) {
                tracing::warn!(path = %crate::log_redaction::loggable(remote_path), error = %crate::log_redaction::loggable(&error), "skipping undecodable remote embedding sidecar");
            }
            None
        }
    }
}
