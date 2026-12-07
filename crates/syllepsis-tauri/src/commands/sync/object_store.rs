//! OpenDAL-backed managed object store, sync provider, and operator construction.

use super::conditional_write::{self, RemoteFingerprintPolicy};
use super::*;

pub(super) struct OpenDalManagedObjectStore {
    op: opendal::blocking::Operator,
}

#[cfg(test)]
impl OpenDalManagedObjectStore {
    /// Wrap an already-built operator (tests use OpenDAL's in-memory backend).
    pub(super) fn from_blocking_operator(op: opendal::blocking::Operator) -> Self {
        OpenDalManagedObjectStore { op }
    }
}

/// An empty OpenDAL in-memory operator built the way production operators are (timeout layer,
/// Tauri runtime), so tests exercise the real OpenDAL list/read/error mapping.
#[cfg(test)]
pub(super) fn in_memory_blocking_operator_for_tests() -> opendal::blocking::Operator {
    let op = opendal::Operator::new(opendal::services::Memory::default())
        .expect("build in-memory OpenDAL operator")
        .finish();
    blocking_operator_with_network_timeouts(op, &OPENDAL_NETWORK_TIMING)
        .expect("wrap in-memory OpenDAL operator")
}

/// The extra operations listing, opening, and deleting cloud notebooks need beyond
/// `ManagedObjectStore`. A trait (not inherent methods) so the in-memory test double can run the
/// same delete/list/download code the OpenDAL store does.
pub(super) trait CloudNotebookObjectStore: ManagedObjectStore {
    /// `Ok(None)` only when the object does not exist; any other failure is an error.
    fn read_if_exists(&self, path: &str) -> Result<Option<Vec<u8>>, String>;

    /// Remove the (by now file-free) directory tree at `prefix`, so a deleted notebook does not
    /// leave an empty folder behind that looks like it still exists.
    fn remove_directory_tree(&mut self, prefix: &str) -> Result<(), String>;
}

impl ManagedObjectStore for OpenDalManagedObjectStore {
    fn list(
        &self,
        prefix: &str,
        depth: syllepsis_core::sync::ManagedObjectListDepth,
    ) -> syllepsis_core::CoreResult<Vec<ManagedObjectEntry>> {
        let entries = self
            .op
            .list_options(
                prefix,
                opendal::options::ListOptions {
                    recursive: depth == syllepsis_core::sync::ManagedObjectListDepth::Recursive,
                    ..Default::default()
                },
            )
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

impl CloudNotebookObjectStore for OpenDalManagedObjectStore {
    fn read_if_exists(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        match self.op.read(path) {
            Ok(buffer) => Ok(Some(buffer.to_vec())),
            Err(error) if error.kind() == opendal::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("opendal read {path}: {error}")),
        }
    }

    fn remove_directory_tree(&mut self, prefix: &str) -> Result<(), String> {
        self.op
            .delete_options(
                prefix,
                opendal::options::DeleteOptions {
                    recursive: true,
                    ..Default::default()
                },
            )
            .map_err(|e| format!("opendal remove directory {prefix}: {e}"))
    }
}

/// The in-memory double has no directories, so removing a tree is a no-op once its files are gone.
impl CloudNotebookObjectStore for syllepsis_core::sync::MemoryManagedObjectStore {
    fn read_if_exists(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.objects().get(path).cloned())
    }

    fn remove_directory_tree(&mut self, _prefix: &str) -> Result<(), String> {
        Ok(())
    }
}

pub(super) struct OpenDalSyncProvider {
    pub(super) provider: String,
    pub(super) op: opendal::blocking::Operator,
}

impl OpenDalSyncProvider {
    fn fingerprint_policy(&self) -> syllepsis_core::CoreResult<RemoteFingerprintPolicy> {
        RemoteFingerprintPolicy::for_provider(&self.provider)
    }
}

impl SyncProvider for OpenDalSyncProvider {
    fn name(&self) -> &str {
        &self.provider
    }

    fn resolved_remote_root(&self) -> String {
        self.op.info().root().to_string()
    }

    fn list(&self, request: &RemoteListingRequest) -> syllepsis_core::CoreResult<RemoteListing> {
        // List recursively (so files in subdirs like `_categories/` are seen) without downloading
        // any content. Index fragments and this device's state carry revisions for files whose
        // listed fingerprint still matches, so most files need no `get()` at all.
        let policy = self.fingerprint_policy()?;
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
        let files = entries
            .into_iter()
            .filter(|entry| entry.metadata().mode() == opendal::EntryMode::FILE)
            .filter_map(|entry| {
                let path = entry.path().trim_start_matches('/').to_string();
                (!path.is_empty()).then(|| ListedRemoteFile {
                    path,
                    remote_fingerprint: policy.project(entry.metadata()),
                })
            });
        // Unreadable fragments come back in the listing (and are logged) instead of vanishing.
        build_remote_listing(
            files,
            request,
            |path| self.get(path),
            |path| Ok(content_revision(&self.get(path)?)),
        )
    }

    fn get(&self, path: &str) -> syllepsis_core::CoreResult<Vec<u8>> {
        self.op
            .read(path)
            .map(|buffer| buffer.to_vec())
            .map_err(|e| syllepsis_core::CoreError::Sync(format!("opendal read {path}: {e}")))
    }

    fn current_fingerprint(
        &self,
        path: &str,
    ) -> syllepsis_core::CoreResult<Option<syllepsis_core::sync::RemoteFingerprint>> {
        conditional_write::current_remote_fingerprint(&self.op, self.fingerprint_policy()?, path)
    }

    fn put_if_remote_unchanged(
        &self,
        path: &str,
        bytes: &[u8],
        expected: &RemoteExpectation,
    ) -> syllepsis_core::CoreResult<PutOutcome> {
        conditional_write::put_if_remote_unchanged(
            &self.op,
            self.fingerprint_policy()?,
            path,
            bytes,
            expected,
        )
    }

    fn delete_if_remote_unchanged(
        &self,
        path: &str,
        expected: &RemoteExpectation,
    ) -> syllepsis_core::CoreResult<DeleteOutcome> {
        conditional_write::delete_if_remote_unchanged(
            &self.op,
            self.fingerprint_policy()?,
            path,
            expected,
        )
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
    blocking_operator_with_network_timeouts(op, &OPENDAL_NETWORK_TIMING)
}

/// Every cloud operator goes through here. A sync pass holds `sync_lock` for its whole run, and
/// OpenDAL's default HTTP client has no timeout, so one request stalled on a half-open connection
/// (after sleep or a network change) would hang the pass and block every later sync until the app
/// restarts. The timeout layer turns such a stall into an error the pass reports.
pub(super) fn blocking_operator_with_network_timeouts(
    op: opendal::Operator,
    timing: &OpenDalNetworkTimingConfig,
) -> Result<opendal::blocking::Operator, String> {
    let op = op.layer(
        opendal::layers::TimeoutLayer::new()
            .with_timeout(timing.metadata_operation_timeout)
            .with_io_timeout(timing.transfer_stall_timeout),
    );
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
