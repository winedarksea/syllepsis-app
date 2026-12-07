//! Crate-wide error type. Every fallible public API returns [`CoreResult`].
//!
//! We keep one flat enum rather than per-module errors: the app surface is small,
//! and a single type keeps the Tauri command boundary trivial to serialize.

use thiserror::Error;

/// Convenience alias used throughout the crate.
pub type CoreResult<T> = Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    /// A note/category/world id did not resolve against the store.
    #[error("not found: {0}")]
    NotFound(String),

    /// A supplied id string was structurally invalid (bad `{type}-{slug}-{ulid}`).
    #[error("invalid id: {0}")]
    InvalidId(String),

    /// Frontmatter or body could not be parsed into the expected shape.
    #[error("parse error in {context}: {message}")]
    Parse { context: String, message: String },

    /// A prior/sort edge would violate an invariant (e.g. a cycle, or a note as a
    /// category's parent).
    #[error("invalid sort relationship: {0}")]
    InvalidSort(String),

    /// A book directory operation would target an invalid or unsafe location.
    #[error("invalid book: {0}")]
    InvalidBook(String),

    /// Underlying filesystem failure from the storage layer.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// YAML (frontmatter) (de)serialization failure.
    #[error("yaml error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    /// JSON (registry / sidecar) (de)serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    /// An LLM provider failed, was not configured, or returned an unusable response.
    #[error("llm error: {0}")]
    Llm(String),

    /// A locked note's protected body cannot change yet: the unlock delay has not elapsed or the
    /// required fact-check has not passed (privacy-security.md "Locked Files").
    #[error("locked: {0}")]
    Locked(String),

    /// A local model could not be fetched, failed integrity verification, or the ONNX runtime
    /// could not load/run it (the shared embedding+LLM model-runtime pattern).
    #[error("model error: {0}")]
    Model(String),

    /// The device has less total RAM than the model's `min_ram_mb`, so it was neither downloaded
    /// nor loaded. Separate from [`CoreError::Model`] so the UI can say "not available on this
    /// device" rather than "not downloaded" (see `onnx/device_memory.rs`).
    #[error(
        "model error: {model_id} needs {required_mb} MB of RAM but this device has {device_mb} MB"
    )]
    InsufficientDeviceMemory {
        model_id: String,
        required_mb: u64,
        device_mb: u64,
    },

    /// A sync or CRDT operation failed: a cloud-storage provider I/O error, a CRDT
    /// merge/snapshot (de)serialization failure, or sync-state bookkeeping (Phase 4).
    #[error("sync error: {0}")]
    Sync(String),

    /// A plugin could not be loaded, was misconfigured, or failed while executing: a malformed
    /// manifest, a missing/invalid WASM module, or an error returned from a plugin call.
    #[error("plugin error: {0}")]
    Plugin(String),

    /// Semantic graph analysis could not produce a valid clustering or projection.
    #[error("graph analysis error: {0}")]
    GraphAnalysis(String),

    /// A PIN-lock operation failed: wrong PIN, tampered/foreign-key ciphertext, an operation
    /// attempted on an asset note that cannot be locked, or the book session is locked. Distinct
    /// from [`CoreError::Locked`], which is the unrelated unlock-delay/fact-check-gate feature.
    #[error("pin-lock error: {0}")]
    PinLock(String),

    /// A note changed after the caller read it (e.g. between a merge preview and its commit), so
    /// the operation was refused rather than overwrite the newer text. Re-read and retry.
    #[error("conflict: {0}")]
    Conflict(String),

    /// A sync pass would delete most of one side (or anything to match an empty side), so nothing
    /// was touched. The refusal names the destination and every path, for the user to confirm
    /// (with its fingerprint) or keep the files (see `sync/deletion_guard.rs`).
    #[error("sync error: {0}")]
    MassDeletionRefused(Box<crate::sync::MassDeletionRefusal>),

    /// A mounted-folder sync target overlaps the book (same folder, inside it, or containing it).
    #[error(
        "sync error: the sync folder {} {overlap} ({}); choose a folder outside the book",
        remote_root.display(),
        book_root.display()
    )]
    SyncFolderOverlapsBook {
        overlap: crate::sync::SyncFolderOverlap,
        remote_root: std::path::PathBuf,
        book_root: std::path::PathBuf,
    },

    /// The sync state was recorded against another remote folder than the one now resolved, and
    /// both the new folder and the book hold syncable files: a first sync would mix two unrelated
    /// sets of notes (pulling one into the book, pushing the other into the folder, turning every
    /// differing note into a conflict). Nothing was touched; the user decides via Forget sync state.
    #[error(
        "sync error: sync now points at {new_remote_root}, which already holds \
         {remote_file_count} file(s), but this book last synced with {previous_remote_root}. \
         Nothing was synced. To sync with the new folder anyway, use Settings › Sync › Forget \
         sync state (which deletes the old state, so the next pass is a fresh first sync)"
    )]
    SyncFolderChangedWithExistingFiles {
        previous_remote_root: String,
        new_remote_root: String,
        remote_file_count: usize,
    },
}

impl CoreError {
    /// Helper for constructing a [`CoreError::Parse`] without repeating the struct
    /// boilerplate at call sites.
    pub fn parse(context: impl Into<String>, message: impl Into<String>) -> Self {
        CoreError::Parse {
            context: context.into(),
            message: message.into(),
        }
    }
}
