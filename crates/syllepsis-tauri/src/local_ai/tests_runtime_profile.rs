//! The embedding lane under a device runtime profile: charging gate, unload requests, app
//! visibility, the free-memory check before a load, and eager idle unload.

use std::sync::atomic::{AtomicUsize, Ordering};

use syllepsis_core::llm::Proposal;
use syllepsis_core::onnx::DeviceMemoryTier;

use super::device_conditions::DeviceConditions;
use super::runners::{EmbeddingLaneRunner, LlmLaneRunner, NoteEmbedOutcome};
use super::test_support::SwitchableConditions;
use super::*;

const TEST_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// How long a test waits to be sure something did *not* happen.
const QUIET_PERIOD: Duration = Duration::from_millis(300);
const PLENTY_OF_FREE_MEMORY_MB: u64 = 8_192;
const TOO_LITTLE_FREE_MEMORY_MB: u64 = 100;

struct NeverUsedLlmRunner;

impl LlmLaneRunner for NeverUsedLlmRunner {
    fn run_llm(&mut self, _job: &LlmJob) -> Result<Proposal, String> {
        Err("not used".into())
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

/// What the fake embedding runner did, shared with the test thread.
#[derive(Default)]
struct RunnerLog {
    notes_embedded: AtomicUsize,
    queries_embedded: AtomicUsize,
    unloads: AtomicUsize,
    loaded: std::sync::atomic::AtomicBool,
}

struct LoggingEmbeddingRunner(Arc<RunnerLog>);

impl EmbeddingLaneRunner for LoggingEmbeddingRunner {
    fn embed_query(&mut self, _job: &QueryJob) -> Result<Embedding, String> {
        self.0.loaded.store(true, Ordering::SeqCst);
        self.0.queries_embedded.fetch_add(1, Ordering::SeqCst);
        Ok(Embedding(vec![1.0]))
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        self.0.loaded.store(true, Ordering::SeqCst);
        self.0.notes_embedded.fetch_add(1, Ordering::SeqCst);
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        self.0.loaded.load(Ordering::SeqCst)
    }
    fn unload_model(&mut self) {
        self.0.loaded.store(false, Ordering::SeqCst);
        self.0.unloads.fetch_add(1, Ordering::SeqCst);
    }
}

fn plugged_in(free_memory_mb: u64) -> DeviceConditions {
    DeviceConditions {
        power_source: PowerSource::Ac,
        available_memory_mb: Some(free_memory_mb),
        ..DeviceConditions::unknown()
    }
}

fn on_battery() -> DeviceConditions {
    DeviceConditions {
        power_source: PowerSource::Battery,
        ..plugged_in(PLENTY_OF_FREE_MEMORY_MB)
    }
}

/// Fresh conditions on every read, and a short poll so gate changes are noticed quickly.
fn responsive_timings() -> LocalAiWorkerTimings {
    LocalAiWorkerTimings {
        maximum_idle_poll_interval: Duration::from_millis(20),
        device_conditions_cache_lifetime: Duration::ZERO,
        low_memory_load_retry_delay: Duration::from_secs(60),
        ..LocalAiWorkerTimings::default()
    }
}

fn worker_on(
    profile: EmbeddingRuntimeProfile,
    conditions: Arc<SwitchableConditions>,
) -> (LocalAiWorker, Arc<RunnerLog>) {
    let log = Arc::new(RunnerLog::default());
    let runner_log = Arc::clone(&log);
    let worker = LocalAiWorker::with_runners_on_device(
        || NeverUsedLlmRunner,
        move || LoggingEmbeddingRunner(runner_log),
        responsive_timings(),
        profile,
        conditions,
    );
    // Policy that allows note jobs everywhere, so only the profile and conditions gate them.
    worker
        .update_policy(LocalAiDevicePolicy {
            generate_note_embeddings: true,
            pause_note_embeddings_on_battery: false,
            note_embedding_debounce_seconds: 0,
            first_embedding_debounce_seconds: 0,
            model_idle_unload_seconds: 600,
            auto_download_embedding_model: false,
        })
        .unwrap();
    (worker, log)
}

fn constrained_phone() -> EmbeddingRuntimeProfile {
    EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Constrained, true)
}

fn full_tier() -> EmbeddingRuntimeProfile {
    EmbeddingRuntimeProfile::for_tier(DeviceMemoryTier::Full, false)
}

fn enqueue(worker: &LocalAiWorker, note_id: &str) {
    worker.enqueue_note_path(
        PathBuf::from("/tmp/book"),
        PathBuf::from("/tmp/models"),
        note_id.into(),
        true,
    );
}

fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + TEST_TIMEOUT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn query(worker: &LocalAiWorker) -> Result<Embedding, String> {
    worker.submit_query_for_roots(
        PathBuf::from("/tmp/book"),
        PathBuf::from("/tmp/models"),
        "query".into(),
    )
}

#[test]
fn constrained_phone_embeds_notes_only_while_charging() {
    let conditions = SwitchableConditions::new(on_battery());
    let (worker, log) = worker_on(constrained_phone(), conditions.clone());
    enqueue(&worker, "note-1");
    std::thread::sleep(QUIET_PERIOD);
    assert_eq!(log.notes_embedded.load(Ordering::SeqCst), 0);
    let status = worker.status();
    assert!(status.note_block_reason.unwrap().contains("charger"));
    assert_eq!(status.blocked_note_jobs, 1);

    conditions.set(plugged_in(PLENTY_OF_FREE_MEMORY_MB));
    wait_until("the note to embed once plugged in", || {
        log.notes_embedded.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn queries_run_on_battery_on_a_constrained_phone() {
    let (worker, log) = worker_on(constrained_phone(), SwitchableConditions::new(on_battery()));
    query(&worker).unwrap();
    assert_eq!(log.queries_embedded.load(Ordering::SeqCst), 1);
}

#[test]
fn constrained_profile_unloads_as_soon_as_the_note_queue_drains() {
    let (worker, log) = worker_on(
        constrained_phone(),
        SwitchableConditions::new(plugged_in(PLENTY_OF_FREE_MEMORY_MB)),
    );
    enqueue(&worker, "note-1");
    wait_until("the eager unload", || {
        log.unloads.load(Ordering::SeqCst) == 1
    });
    assert_eq!(log.notes_embedded.load(Ordering::SeqCst), 1);
    wait_until("status to show the model unloaded", || {
        !worker.status().embedding_model_loaded
    });
}

#[test]
fn constrained_profile_keeps_the_model_after_a_search_for_the_next_one() {
    let (worker, log) = worker_on(
        constrained_phone(),
        SwitchableConditions::new(plugged_in(PLENTY_OF_FREE_MEMORY_MB)),
    );
    query(&worker).unwrap();
    std::thread::sleep(QUIET_PERIOD);
    assert_eq!(log.unloads.load(Ordering::SeqCst), 0);
    assert!(worker.status().embedding_model_loaded);
    // A note job after the search ends the window: the drained queue unloads at once.
    enqueue(&worker, "note-1");
    wait_until("the unload after the note job", || {
        log.unloads.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn an_unload_request_drops_a_loaded_model_on_the_full_tier() {
    let (worker, log) = worker_on(
        full_tier(),
        SwitchableConditions::new(plugged_in(PLENTY_OF_FREE_MEMORY_MB)),
    );
    query(&worker).unwrap();
    wait_until("status to show the model loaded", || {
        worker.status().embedding_model_loaded
    });
    std::thread::sleep(QUIET_PERIOD);
    assert_eq!(
        log.unloads.load(Ordering::SeqCst),
        0,
        "the policy's 600 s idle unload has not elapsed"
    );

    worker.request_model_unload();
    wait_until("the requested unload", || {
        log.unloads.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn hiding_the_app_pauses_note_jobs_and_unloads_on_a_constrained_device() {
    let mut profile = constrained_phone();
    // Keep the model resident between jobs so the hide is what unloads it.
    profile.idle_unload_seconds_cap = None;
    let (worker, log) = worker_on(
        profile,
        SwitchableConditions::new(plugged_in(PLENTY_OF_FREE_MEMORY_MB)),
    );
    query(&worker).unwrap();
    worker.set_app_visible(false);
    wait_until("the hide to unload the model", || {
        log.unloads.load(Ordering::SeqCst) == 1
    });
    enqueue(&worker, "note-1");
    std::thread::sleep(QUIET_PERIOD);
    assert_eq!(log.notes_embedded.load(Ordering::SeqCst), 0);
    assert!(worker
        .status()
        .note_block_reason
        .unwrap()
        .contains("background"));

    worker.set_app_visible(true);
    wait_until("the note to embed once visible", || {
        log.notes_embedded.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn low_free_memory_refuses_queries_and_defers_note_jobs() {
    let conditions = SwitchableConditions::new(plugged_in(TOO_LITTLE_FREE_MEMORY_MB));
    let (worker, log) = worker_on(constrained_phone(), conditions);
    let error = query(&worker).unwrap_err();
    assert!(error.contains("free memory"), "{error}");

    enqueue(&worker, "note-1");
    wait_until("the note job to be deferred", || {
        worker.status().waiting_for_free_memory
    });
    assert_eq!(log.notes_embedded.load(Ordering::SeqCst), 0);
    let status = worker.status();
    assert_eq!(status.pending_note_jobs, 1, "the job is kept, not dropped");
    assert_eq!(status.blocked_note_jobs, 1);
    assert!(status.note_block_reason.unwrap().contains("free memory"));
}

#[test]
fn a_device_without_a_memory_floor_never_checks_free_memory() {
    let (worker, log) = worker_on(
        full_tier(),
        SwitchableConditions::new(plugged_in(TOO_LITTLE_FREE_MEMORY_MB)),
    );
    query(&worker).unwrap();
    assert_eq!(log.queries_embedded.load(Ordering::SeqCst), 1);
}
