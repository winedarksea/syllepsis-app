//! The worker's status snapshot and the note gate as the lanes and status view apply it.

use std::time::Instant;

use chrono::Utc;
use serde::Serialize;

use super::device_conditions::DeviceConditions;
use super::lanes::lock_worker_state;
use super::note_gate::{note_generation_block_reason, NoteGateInputs};
use super::runtime_profile::EmbeddingRuntimeProfile;
use super::{LocalAiDevicePolicy, LocalAiWorker, Shared, WorkerState};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LocalAiFailure {
    pub occurred_at: chrono::DateTime<Utc>,
    pub job: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LocalAiWorkerStatus {
    pub current_job: Option<String>,
    pub pending_llm_jobs: usize,
    pub pending_query_jobs: usize,
    pub pending_note_jobs: usize,
    pub blocked_note_jobs: usize,
    pub note_block_reason: Option<String>,
    pub conditions: DeviceConditions,
    pub runtime_profile: EmbeddingRuntimeProfile,
    pub policy: LocalAiDevicePolicy,
    /// The embedder is in memory now (it unloads when idle, under memory pressure, or when the
    /// app is hidden on a constrained device).
    pub embedding_model_loaded: bool,
    /// The last load was deferred for lack of free memory and is waiting to retry.
    pub waiting_for_free_memory: bool,
    pub recent_failures: Vec<LocalAiFailure>,
}

/// Mobile treats an unreported power source as battery; see `DeviceConditions::is_charging`.
const UNKNOWN_POWER_COUNTS_AS_BATTERY: bool = cfg!(mobile);

/// Why background note jobs may not run now, from the policy, profile, conditions and app
/// visibility. `conditions` is a snapshot the caller read *before* taking the state lock: on
/// Android a read crosses JNI to the main thread, which may itself be waiting for that lock.
pub(super) fn policy_note_block_reason(
    shared: &Shared,
    state: &WorkerState,
    conditions: &DeviceConditions,
) -> Option<String> {
    note_generation_block_reason(&NoteGateInputs {
        policy: &state.policy,
        profile: &shared.profile,
        conditions: Some(conditions),
        app_visible: state.app_visible,
        unknown_power_counts_as_battery: UNKNOWN_POWER_COUNTS_AS_BATTERY,
    })
}

pub(super) fn waiting_for_free_memory(state: &WorkerState) -> bool {
    state
        .memory_deferral_until
        .is_some_and(|until| until > Instant::now())
}

impl LocalAiWorker {
    pub fn status(&self) -> LocalAiWorkerStatus {
        let conditions = self.shared.conditions.current();
        let state = lock_worker_state(&self.shared);
        let policy_block = policy_note_block_reason(&self.shared, &state, &conditions);
        let waiting_for_memory = waiting_for_free_memory(&state);
        let model_blocked = state.note_block_reason.is_some();
        let pending_note_jobs = state.note_jobs.len() + state.blocked_note_jobs.len();
        let all_pending_blocked = policy_block.is_some() || model_blocked || waiting_for_memory;
        let note_block_reason = state
            .note_block_reason
            .clone()
            .or(policy_block)
            .or_else(|| {
                waiting_for_memory.then(|| {
                    "Waiting for free memory before loading the embedding model".to_string()
                })
            });
        LocalAiWorkerStatus {
            // Generation is what the user asked for, so it is the job worth showing.
            current_job: state
                .current_llm_job
                .clone()
                .or_else(|| state.current_embedding_job.clone()),
            pending_llm_jobs: state.llm_jobs.len(),
            pending_query_jobs: state.query_jobs.len(),
            pending_note_jobs,
            blocked_note_jobs: if all_pending_blocked {
                pending_note_jobs
            } else {
                state.blocked_note_jobs.len()
            },
            note_block_reason,
            conditions,
            runtime_profile: self.shared.profile.clone(),
            policy: state.policy.clone(),
            embedding_model_loaded: state.embedding_model_loaded,
            waiting_for_free_memory: waiting_for_memory,
            recent_failures: state.recent_failures.iter().cloned().collect(),
        }
    }
}
