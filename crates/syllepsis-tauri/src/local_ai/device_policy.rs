//! Device-local local-AI policy (not book config): what background work may run on this device,
//! its accepted numeric ranges, and its preferences file.
//!
//! The ranges are enforced on every way a policy reaches the worker (the update command and the
//! preferences file load). The settings UI mirrors them in
//! `frontend/src/views/settings/settingsNumberRanges.ts` (`localAiDevicePolicy`); keep the two in
//! step. Unchecked, `u64::MAX` seconds made `Instant::now() + delay` panic on the note-save
//! enqueue path, and a huge-but-valid value parked note embeddings for millennia without an error.

use std::ops::RangeInclusive;
use std::path::Path;

use serde::{Deserialize, Serialize};

const ONE_DAY_IN_SECONDS: u64 = 86_400;

/// Zero is meaningful: embed as soon as a note is saved.
pub const NOTE_EMBEDDING_DEBOUNCE_SECONDS_RANGE: RangeInclusive<u64> = 0..=ONE_DAY_IN_SECONDS;
/// Zero is meaningful: a note without any embedding is embedded as soon as it is saved.
pub const FIRST_EMBEDDING_DEBOUNCE_SECONDS_RANGE: RangeInclusive<u64> = 0..=ONE_DAY_IN_SECONDS;
/// Zero is meaningful: unload a model as soon as its lane goes idle.
pub const MODEL_IDLE_UNLOAD_SECONDS_RANGE: RangeInclusive<u64> = 0..=ONE_DAY_IN_SECONDS;
/// Ten minutes: reloading the embedder costs seconds of CPU and hundreds of MB of churn, so a
/// short idle gap (the old 30 s) unloaded and reloaded it between ordinary bursts of note saves.
pub const DEFAULT_MODEL_IDLE_UNLOAD_SECONDS: u64 = 600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LocalAiDevicePolicy {
    pub generate_note_embeddings: bool,
    pub pause_note_embeddings_on_battery: bool,
    pub note_embedding_debounce_seconds: u64,
    /// Debounce for a note that has no embedding sidecar yet (a new capture), so overlap
    /// detection can run while the user is still writing it rather than a minute later.
    pub first_embedding_debounce_seconds: u64,
    pub model_idle_unload_seconds: u64,
    /// Phones only: fetch the embedding model by themselves (on unmetered Wi-Fi, while charging,
    /// with room to spare). "Remove model" turns it off so the model does not come straight back.
    pub auto_download_embedding_model: bool,
}

impl Default for LocalAiDevicePolicy {
    fn default() -> Self {
        LocalAiDevicePolicy {
            generate_note_embeddings: true,
            // Phones embed while charging by default; a constrained phone forces it regardless
            // (local_ai runtime profile).
            pause_note_embeddings_on_battery: cfg!(mobile),
            note_embedding_debounce_seconds: 60,
            first_embedding_debounce_seconds: 3,
            model_idle_unload_seconds: DEFAULT_MODEL_IDLE_UNLOAD_SECONDS,
            auto_download_embedding_model: true,
        }
    }
}

fn require_seconds_within(
    setting: &str,
    value: u64,
    accepted_range: &RangeInclusive<u64>,
) -> Result<(), String> {
    if accepted_range.contains(&value) {
        return Ok(());
    }
    Err(format!(
        "{setting} must be between {} and {} seconds (got {value})",
        accepted_range.start(),
        accepted_range.end()
    ))
}

impl LocalAiDevicePolicy {
    pub fn validate(&self) -> Result<(), String> {
        require_seconds_within(
            "note_embedding_debounce_seconds",
            self.note_embedding_debounce_seconds,
            &NOTE_EMBEDDING_DEBOUNCE_SECONDS_RANGE,
        )?;
        require_seconds_within(
            "first_embedding_debounce_seconds",
            self.first_embedding_debounce_seconds,
            &FIRST_EMBEDDING_DEBOUNCE_SECONDS_RANGE,
        )?;
        require_seconds_within(
            "model_idle_unload_seconds",
            self.model_idle_unload_seconds,
            &MODEL_IDLE_UNLOAD_SECONDS_RANGE,
        )
    }
}

/// The policy stored at `path`. `Ok(None)` only when no preferences file exists yet; an
/// unreadable, unparseable or out-of-range file is an error so the caller can surface it instead
/// of silently running a policy the user never chose.
pub(super) fn read_device_policy_file(path: &Path) -> Result<Option<LocalAiDevicePolicy>, String> {
    let json = match std::fs::read_to_string(path) {
        Ok(json) => json,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("read {}: {error}", path.display())),
    };
    let policy: LocalAiDevicePolicy = serde_json::from_str(&json)
        .map_err(|error| format!("parse {}: {error}", path.display()))?;
    policy
        .validate()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(Some(policy))
}

pub(super) fn write_device_policy_file(
    path: &Path,
    policy: &LocalAiDevicePolicy,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let json = serde_json::to_vec_pretty(policy).map_err(|error| error.to_string())?;
    std::fs::write(path, json).map_err(|error| error.to_string())
}
