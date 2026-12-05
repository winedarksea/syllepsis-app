//! OpenDAL-backed managed object store, sync provider, and operator construction.

use super::*;

pub(super) struct OpenDalManagedObjectStore {
    op: opendal::blocking::Operator,
}

impl OpenDalManagedObjectStore {
    pub(super) fn list_recursive(&self, prefix: &str) -> Result<Vec<ManagedObjectEntry>, String> {
        let entries = self
            .op
            .list_options(
                prefix,
                opendal::options::ListOptions {
                    recursive: true,
                    ..Default::default()
                },
            )
            .map_err(|e| format!("opendal recursive list {prefix}: {e}"))?;
        Ok(entries
            .into_iter()
            .filter(|entry| entry.metadata().mode() == opendal::EntryMode::FILE)
            .map(|entry| ManagedObjectEntry {
                path: entry.path().to_string(),
                size: entry.metadata().content_length(),
            })
            .collect())
    }
}

impl ManagedObjectStore for OpenDalManagedObjectStore {
    fn list(&self, prefix: &str) -> syllepsis_core::CoreResult<Vec<ManagedObjectEntry>> {
        let entries = self
            .op
            .list(prefix)
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal list {prefix}: {e}")))?;
        Ok(entries
            .into_iter()
            .filter(|entry| entry.metadata().mode() == opendal::EntryMode::FILE)
            .map(|entry| ManagedObjectEntry {
                path: entry.path().to_string(),
                size: entry.metadata().content_length(),
            })
            .collect())
    }

    fn get(&self, path: &str) -> syllepsis_core::CoreResult<Vec<u8>> {
        self.op
            .read(path)
            .map(|buffer| buffer.to_vec())
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal read {path}: {e}")))
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> syllepsis_core::CoreResult<()> {
        self.op
            .write(path, bytes.to_vec())
            .map(|_| ())
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal write {path}: {e}")))
    }

    fn delete(&mut self, path: &str) -> syllepsis_core::CoreResult<()> {
        self.op
            .delete(path)
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal delete {path}: {e}")))
    }
}

pub(super) struct OpenDalSyncProvider {
    pub(super) provider: String,
    pub(super) op: opendal::blocking::Operator,
}

impl SyncProvider for OpenDalSyncProvider {
    fn name(&self) -> &str {
        &self.provider
    }

    fn list(&self) -> syllepsis_core::CoreResult<Vec<RemoteEntry>> {
        // List recursively (so files in subdirs like `_categories/` are seen) without downloading
        // any content. Each device's index fragments under `_sync_index/` carry the revisions, so
        // most files need no `get()` at all — only the ones the planner will actually pull.
        let entries = self
            .op
            .list_options(
                "",
                opendal::options::ListOptions {
                    recursive: true,
                    ..Default::default()
                },
            )
            .map_err(|e| {
                syllepsis_core::CoreError::Sync(format!("opendal recursive list cloud root: {e}"))
            })?;
        let mut listed = Vec::new();
        let mut fragments = Vec::new();
        for entry in entries {
            if entry.metadata().mode() != opendal::EntryMode::FILE {
                continue;
            }
            let path = entry.path().trim_start_matches('/').to_string();
            if path.is_empty() {
                continue;
            }
            if is_cloud_index_path(&path) {
                if path.ends_with(".json") {
                    if let Ok(bytes) = self.get(&path) {
                        if let Ok(fragment) = serde_json::from_slice::<CloudIndexFragment>(&bytes) {
                            fragments.push(fragment);
                        }
                    }
                }
                continue;
            }
            listed.push(ListedRemoteFile {
                path,
                size: entry.metadata().content_length(),
            });
        }
        let index = CloudIndex::merge(fragments);
        build_remote_entries(listed, &index, |path| {
            Ok(content_revision(&self.get(path)?))
        })
    }

    fn get(&self, path: &str) -> syllepsis_core::CoreResult<Vec<u8>> {
        self.op
            .read(path)
            .map(|buffer| buffer.to_vec())
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal read {path}: {e}")))
    }

    fn put(&self, path: &str, bytes: &[u8]) -> syllepsis_core::CoreResult<RemoteRevision> {
        self.op
            .write(path, bytes.to_vec())
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal write {path}: {e}")))?;
        Ok(content_revision(bytes))
    }

    fn delete(&self, path: &str) -> syllepsis_core::CoreResult<()> {
        self.op
            .delete(path)
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal delete {path}: {e}")))
    }

    fn publish_index(
        &self,
        actor: &str,
        author: &str,
        book_id: &str,
        entries: &std::collections::BTreeMap<String, IndexEntry>,
    ) -> syllepsis_core::CoreResult<()> {
        let fragment = CloudIndexFragment::new(book_id, actor, author, entries.clone());
        let path = fragment_path(author, actor);
        let bytes = serde_json::to_vec_pretty(&fragment).map_err(|e| {
            syllepsis_core::CoreError::Sync(format!("serialize cloud index fragment: {e}"))
        })?;
        self.op
            .write(&path, bytes)
            .map(|_| ())
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal write {path}: {e}")))
    }
}

/// Takes the remote root (not `&Book`) so callers can build it after releasing the book mutex:
/// this resolves credentials, which may refresh over the network.
pub(super) fn opendal_sync_provider_for(
    state: &AppState,
    provider: &str,
    remote_root: &str,
) -> Result<OpenDalSyncProvider, String> {
    let op = opendal_operator_for(state, provider, remote_root)?;
    Ok(OpenDalSyncProvider {
        provider: provider.to_string(),
        op,
    })
}

pub(super) fn opendal_store_for(
    state: &AppState,
    provider: &str,
) -> Result<OpenDalManagedObjectStore, String> {
    opendal_operator_for(state, provider, "/").map(|op| OpenDalManagedObjectStore { op })
}

pub(super) fn opendal_operator_for(
    state: &AppState,
    provider: &str,
    root: &str,
) -> Result<opendal::blocking::Operator, String> {
    let credentials = credentials_for(state, provider)?;
    let op = match provider {
        "google_drive" => {
            let mut builder = opendal::services::Gdrive::default();
            builder = builder.root(root);
            apply_opendal_tokens_gdrive(builder, &credentials)?
        }
        "dropbox" => {
            let mut builder = opendal::services::Dropbox::default();
            builder = builder.root(root);
            apply_opendal_tokens_dropbox(builder, &credentials)?
        }
        "onedrive" => {
            let mut builder = opendal::services::Onedrive::default();
            builder = builder.root(root);
            apply_opendal_tokens_onedrive(builder, &credentials)?
        }
        other => return Err(format!("unknown cloud sync provider: {other}")),
    };
    let runtime_handle = tauri::async_runtime::handle();
    let _runtime_guard = runtime_handle.inner().enter();
    opendal::blocking::Operator::new(op)
        .map_err(|e| format!("create blocking OpenDAL operator: {e}"))
}

fn apply_opendal_tokens_gdrive(
    mut builder: opendal::services::Gdrive,
    credentials: &CloudCredentials,
) -> Result<opendal::Operator, String> {
    builder = builder.client_id(&credentials.client_id);
    if let Some(token) = &credentials.access_token {
        builder = builder.access_token(token);
    } else if let Some(token) = &credentials.refresh_token {
        builder = builder.refresh_token(token);
        builder = builder.client_secret(credentials.client_secret.as_deref().unwrap_or(""));
    }
    opendal::Operator::new(builder)
        .map(|builder| builder.finish())
        .map_err(|e| format!("build Google Drive operator: {e}"))
}

fn apply_opendal_tokens_dropbox(
    mut builder: opendal::services::Dropbox,
    credentials: &CloudCredentials,
) -> Result<opendal::Operator, String> {
    builder = builder.client_id(&credentials.client_id);
    if let Some(token) = &credentials.access_token {
        builder = builder.access_token(token);
    }
    if let Some(token) = &credentials.refresh_token {
        builder = builder.refresh_token(token);
    }
    opendal::Operator::new(builder)
        .map(|builder| builder.finish())
        .map_err(|e| format!("build Dropbox operator: {e}"))
}

fn apply_opendal_tokens_onedrive(
    mut builder: opendal::services::Onedrive,
    credentials: &CloudCredentials,
) -> Result<opendal::Operator, String> {
    builder = builder.client_id(&credentials.client_id);
    if let Some(token) = &credentials.access_token {
        builder = builder.access_token(token);
    }
    if let Some(token) = &credentials.refresh_token {
        builder = builder.refresh_token(token);
    }
    opendal::Operator::new(builder)
        .map(|builder| builder.finish())
        .map_err(|e| format!("build OneDrive operator: {e}"))
}
