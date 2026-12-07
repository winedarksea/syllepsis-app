//! A fragment-aware test double mirroring [`LocalFolderSync`](super::local_folder::LocalFolderSync)
//! but implementing the cheap `list()` (read fragments instead of hashing every file) and
//! `publish_index`, the way the cloud providers do. Hooks let tests count downloads, fail a
//! publish, and change the remote between the listing and a put.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::error::{CoreError, CoreResult};
use crate::sync::cloud_index::{
    build_remote_listing, fragment_path, CloudIndexFragment, IndexEntry, ListedRemoteFile,
};
use crate::sync::folder_remote_files::{
    delete_folder_file_if_unchanged, folder_file_fingerprint, folder_fingerprint_from_metadata,
    put_folder_file_if_unchanged,
};
use crate::sync::local_folder::content_revision;
use crate::sync::provider::{
    DeleteOutcome, PutOutcome, RemoteExpectation, RemoteFingerprint, RemoteListing,
    RemoteListingRequest, SyncProvider, LOCAL_FOLDER_ID,
};

/// A change another device makes to the remote around the put of one path.
type ConcurrentRemoteChange = Box<dyn FnOnce() + Send>;

/// When a [`ConcurrentRemoteChange`] runs relative to the put it is attached to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConcurrentChangeTiming {
    BeforePut,
    AfterPut,
    /// After `list()` enumerated the files, before it downloads this one to price it.
    BeforeListingDownload,
}

pub(crate) struct IndexedLocalFolderSync {
    root: PathBuf,
    /// As for the plain folder provider: no write or delete may resolve into the book.
    canonical_book_root: PathBuf,
    /// File bodies fetched (fragments are read out of band and not counted): the bandwidth metric.
    get_count: Arc<AtomicUsize>,
    fail_next_publish: Arc<AtomicBool>,
    concurrent_change: Mutex<Option<(String, ConcurrentChangeTiming, ConcurrentRemoteChange)>>,
    /// Behave like Drive, Dropbox and the plain folder: receipts carry no fingerprint. Otherwise
    /// receipts behave like OneDrive's, whose write response describes our own bytes.
    receipts_without_fingerprint: AtomicBool,
}

impl IndexedLocalFolderSync {
    pub(crate) fn open(
        root: impl Into<PathBuf>,
        book_root: &Path,
    ) -> CoreResult<IndexedLocalFolderSync> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(IndexedLocalFolderSync {
            root,
            canonical_book_root: book_root.canonicalize()?,
            get_count: Arc::new(AtomicUsize::new(0)),
            fail_next_publish: Arc::new(AtomicBool::new(false)),
            concurrent_change: Mutex::new(None),
            receipts_without_fingerprint: AtomicBool::new(false),
        })
    }

    /// Return receipts without a fingerprint, as Drive, Dropbox and the plain folder do.
    pub(crate) fn return_receipts_without_fingerprint(&self) {
        self.receipts_without_fingerprint
            .store(true, Ordering::SeqCst);
    }

    /// Run `change` once, right after the put of `path` lands.
    pub(crate) fn change_remote_after_put_of(
        &self,
        path: impl Into<String>,
        change: impl FnOnce() + Send + 'static,
    ) {
        self.arm_concurrent_change(path, ConcurrentChangeTiming::AfterPut, change);
    }

    /// Run `change` once, after `list()` enumerated `path` but before it downloads it: the listed
    /// fingerprint and the hashed bytes then describe different versions.
    pub(crate) fn change_remote_before_listing_download_of(
        &self,
        path: impl Into<String>,
        change: impl FnOnce() + Send + 'static,
    ) {
        self.arm_concurrent_change(path, ConcurrentChangeTiming::BeforeListingDownload, change);
    }

    fn arm_concurrent_change(
        &self,
        path: impl Into<String>,
        timing: ConcurrentChangeTiming,
        change: impl FnOnce() + Send + 'static,
    ) {
        *self.concurrent_change.lock().unwrap() = Some((path.into(), timing, Box::new(change)));
    }

    /// A shared handle to the content-fetch counter, so a caller that has moved the provider into a
    /// `Box<dyn SyncProvider>` can still observe how many file bodies were fetched.
    pub(crate) fn get_count_handle(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.get_count)
    }

    /// Make the next `publish_index` fail (a dropped connection at the end of a pass).
    pub(crate) fn fail_next_publish(&self) {
        self.fail_next_publish.store(true, Ordering::SeqCst);
    }

    /// Run `change` once, right before the put of `path`: after the pass listed the remote.
    pub(crate) fn change_remote_before_put_of(
        &self,
        path: impl Into<String>,
        change: impl FnOnce() + Send + 'static,
    ) {
        self.arm_concurrent_change(path, ConcurrentChangeTiming::BeforePut, change);
    }

    fn full(&self, rel: &str) -> PathBuf {
        let mut path = self.root.clone();
        for segment in rel.split('/').filter(|s| !s.is_empty()) {
            path.push(segment);
        }
        path
    }

    fn run_concurrent_change(&self, path: &str, timing: ConcurrentChangeTiming) {
        let mut pending = self.concurrent_change.lock().unwrap();
        if pending
            .as_ref()
            .is_some_and(|(target, when, _)| target == path && *when == timing)
        {
            let (_, _, change) = pending.take().expect("checked above");
            drop(pending);
            change();
        }
    }
}

impl SyncProvider for IndexedLocalFolderSync {
    fn name(&self) -> &str {
        LOCAL_FOLDER_ID
    }

    fn resolved_remote_root(&self) -> String {
        self.root.display().to_string()
    }

    fn list(&self, request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        let mut files = Vec::new();
        collect_files(&self.root, &self.root, &mut files)?;
        build_remote_listing(
            files,
            request,
            |path| Ok(std::fs::read(self.full(path))?),
            |path| {
                self.run_concurrent_change(path, ConcurrentChangeTiming::BeforeListingDownload);
                self.get_count.fetch_add(1, Ordering::Relaxed);
                Ok(content_revision(&std::fs::read(self.full(path))?))
            },
        )
    }

    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
        self.get_count.fetch_add(1, Ordering::Relaxed);
        std::fs::read(self.full(path))
            .map_err(|e| CoreError::Sync(format!("remote get {path}: {e}")))
    }

    fn current_fingerprint(&self, path: &str) -> CoreResult<Option<RemoteFingerprint>> {
        folder_file_fingerprint(&self.full(path))
    }

    fn put_if_remote_unchanged(
        &self,
        path: &str,
        bytes: &[u8],
        expected: &RemoteExpectation,
    ) -> CoreResult<PutOutcome> {
        self.run_concurrent_change(path, ConcurrentChangeTiming::BeforePut);
        let mut outcome = put_folder_file_if_unchanged(
            &self.full(path),
            path,
            bytes,
            expected,
            &self.canonical_book_root,
        )?;
        if let PutOutcome::Written(receipt) = &mut outcome {
            // Like a OneDrive write response, this stat describes our bytes: only this double's
            // hooks write the folder concurrently, and they run after it.
            if !self.receipts_without_fingerprint.load(Ordering::SeqCst) {
                receipt.remote_fingerprint = folder_file_fingerprint(&self.full(path))?;
            }
            self.run_concurrent_change(path, ConcurrentChangeTiming::AfterPut);
        }
        Ok(outcome)
    }

    fn delete_if_remote_unchanged(
        &self,
        path: &str,
        expected: &RemoteExpectation,
    ) -> CoreResult<DeleteOutcome> {
        delete_folder_file_if_unchanged(&self.full(path), path, expected, &self.canonical_book_root)
    }

    fn publish_index(
        &self,
        actor: &str,
        author: &str,
        book_id: &str,
        entries: &BTreeMap<String, IndexEntry>,
    ) -> CoreResult<()> {
        if self.fail_next_publish.swap(false, Ordering::SeqCst) {
            return Err(CoreError::Sync("publish index: connection dropped".into()));
        }
        let fragment = CloudIndexFragment::new(book_id, actor, author, entries.clone());
        let path = fragment_path(author, actor);
        let bytes = serde_json::to_vec_pretty(&fragment)?;
        let full = self.full(&path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&full, bytes)
            .map_err(|e| CoreError::Sync(format!("publish index {path}: {e}")))
    }
}

fn collect_files(dir: &Path, root: &Path, out: &mut Vec<ListedRemoteFile>) -> CoreResult<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_files(&path, root, out)?;
        } else if let Ok(rel) = path.strip_prefix(root) {
            let posix = rel
                .components()
                .filter_map(|c| c.as_os_str().to_str())
                .collect::<Vec<_>>()
                .join("/");
            out.push(ListedRemoteFile {
                path: posix,
                remote_fingerprint: folder_fingerprint_from_metadata(&std::fs::metadata(&path)?),
            });
        }
    }
    Ok(())
}
