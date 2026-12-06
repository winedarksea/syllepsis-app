//! The critical section every local mutation of a sync pass runs in.
//!
//! A pass reads local files, talks to the network, then writes local files. The host app's own
//! writers (editor saves) serialise on a lock the engine knows nothing about, so the host hands
//! the engine a [`LocalApplyGate`] that takes that lock. Each local apply re-hashes the target
//! under the gate and writes only if it still holds the bytes the decision was computed from
//! ([`SyncEngine::apply_local_if_unchanged`]): a save is then either wholly before the check (and
//! the write is skipped) or wholly after the write (and meets the save path's stale-baseline
//! merge). Network I/O never runs inside the gate, so a save waits on disk writes only.

use std::sync::Arc;

use super::SyncEngine;
use crate::error::CoreResult;
use crate::sync::local_folder::content_revision;

/// Runs a pass's local writes inside the host's writer lock.
///
/// Contract for implementors: run `apply` exactly once while holding the lock and return its
/// result. Contract for the engine: `apply` does local disk I/O only — no network, and nothing
/// that takes the host's lock again (that would deadlock).
pub trait LocalApplyGate: Send + Sync {
    fn run(&self, apply: &mut dyn FnMut() -> CoreResult<()>) -> CoreResult<()>;
}

/// No lock: for callers already holding the host's writer lock for the whole pass (folder sync)
/// and for books no other writer can reach (a fresh `Book` synced before it is installed, tests).
pub struct NoLocalApplyGate;

impl LocalApplyGate for NoLocalApplyGate {
    fn run(&self, apply: &mut dyn FnMut() -> CoreResult<()>) -> CoreResult<()> {
        apply()
    }
}

/// Whether a gated local apply ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LocalApplyOutcome {
    Applied,
    /// The target no longer held the expected bytes; nothing was written.
    ChangedDuringPass,
}

impl SyncEngine {
    /// Use `gate` for every local write of the pass (default: [`NoLocalApplyGate`]).
    pub fn with_local_apply_gate(mut self, gate: Arc<dyn LocalApplyGate>) -> Self {
        self.local_apply_gate = gate;
        self
    }

    /// The local file's content hash right now, or `None` if it does not exist.
    pub(super) fn current_local_hash(&self, rel: &str) -> CoreResult<Option<String>> {
        match std::fs::read(self.full_contained(rel)?) {
            Ok(bytes) => Ok(Some(content_revision(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Under the gate, run `apply` only if `rel` still hashes to `expected_local_hash` (`None`:
    /// still absent). Every write `apply` makes — the live file, its sidecar, conflict copies,
    /// trash moves — is guarded by this one check, so they land together or not at all.
    pub(super) fn apply_local_if_unchanged(
        &self,
        rel: &str,
        expected_local_hash: Option<&str>,
        apply: &mut dyn FnMut() -> CoreResult<()>,
    ) -> CoreResult<LocalApplyOutcome> {
        let mut outcome = LocalApplyOutcome::ChangedDuringPass;
        self.local_apply_gate.run(&mut || {
            if self.current_local_hash(rel)?.as_deref() != expected_local_hash {
                return Ok(());
            }
            apply()?;
            outcome = LocalApplyOutcome::Applied;
            Ok(())
        })?;
        Ok(outcome)
    }

    /// Under the gate, run `apply`, which makes its own decision from what it reads there.
    pub(super) fn apply_local_under_gate(
        &self,
        apply: &mut dyn FnMut() -> CoreResult<()>,
    ) -> CoreResult<()> {
        self.local_apply_gate.run(apply)
    }
}
