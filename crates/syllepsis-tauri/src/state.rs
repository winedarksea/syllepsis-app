//! Global application state threaded through Tauri commands via [`tauri::State`].

use crate::book_lock::lock_book;
use crate::book_watcher::BookWatcher;
use crate::commands::merge_unify_llm::MergeUnifyJobResult;
use crate::commands::sync::PendingMassDeletionRefusals;
use crate::commands::text_import_llm::ImportLlmJobResult;
use crate::local_ai::LocalAiWorker;
use crate::note_open_history::NoteOpenHistoryRegistry;
use crate::pin_session::PinSession;
use crate::secrets::CachedSecretsVault;
use crate::server::ServerHandle;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use syllepsis_core::app::llm::QueuedLlmJobResult;
pub use syllepsis_core::app::search_cache::CacheScope;
use syllepsis_core::app::search_cache::SearchCorpusCache;
use syllepsis_core::graph_analysis::{
    current_corpus_fingerprint, GraphAnalysisRequest, GraphAnalysisResult, SemanticGraphCorpus,
};
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::storage::Book;

pub const MODEL_CACHE_ENV_VAR: &str = "SYLLEPSIS_MODEL_CACHE";

/// Analysis results kept per corpus. umap-rs takes no seed, so recomputing a layout for an
/// unchanged corpus moves every node; reusing the result keeps the graph still between visits.
const GRAPH_RESULTS_CACHED_PER_CORPUS: usize = 16;

struct CachedGraphCorpus {
    fingerprint: String,
    corpus: Arc<SemanticGraphCorpus>,
    /// Keyed by the serialized request, so each mode and parameter set keeps its own layout.
    results_by_request: HashMap<String, Arc<GraphAnalysisResult>>,
}

pub struct QueuedLlmJobRecord {
    pub result: QueuedLlmJobResult,
    /// Carries the job's cancellation flag (`options.cancellation`), shared with the decode loop.
    pub options: LlmTaskOptions,
    pub dismissed: bool,
    /// The book the job was queued in. Generation reads from it and the result is stored only
    /// while that same book is open (see `commands::llm::require_job_book`).
    pub book_root: PathBuf,
}

pub struct CachedCloudLlmModels {
    pub model_ids: Vec<String>,
    pub fetched_at: SystemTime,
}

pub struct CachedCloudLlmCredentials {
    pub api_key: Option<String>,
    pub base_url: Option<String>,
}

pub struct CachedCloudSyncCredentials {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub access_token: Option<String>,
    pub access_token_expires_at: Option<SystemTime>,
    pub refresh_token: Option<String>,
}

/// Transient OAuth handshake state held only in memory for the seconds-long connect flow, so the
/// PKCE verifier and CSRF state never create their own keychain items.
#[derive(Clone)]
pub struct PendingOAuth {
    pub state: String,
    pub verifier: String,
}

/// The single app-level state. The open book is behind a Mutex; `None` means no book
/// is open yet (the user hasn't opened or created one in this session).
pub struct AppState {
    /// Shared (`Arc`) so a sync pass can hold it as its `BookMutexGate` beyond a borrow of `AppState`.
    pub book: Arc<Mutex<Option<Book>>>,
    graph_corpus: Mutex<Option<CachedGraphCorpus>>,
    /// The open book's default search corpus, shared by search, related notes and diagnostics.
    pub search_cache: SearchCorpusCache,
    /// The open book's external-change watcher (`book_watcher`).
    pub file_watcher: Mutex<Option<BookWatcher>>,
    pub local_ai: LocalAiWorker,
    /// Phones' automatic embedding-model download (`model_provisioning`).
    pub model_provisioner: crate::model_provisioning::SharedEmbeddingModelProvisioner,
    pub llm_jobs: Arc<Mutex<HashMap<String, QueuedLlmJobRecord>>>,
    /// Import-split chunk jobs (session-scoped, pre-note flow — never commentary notes).
    pub import_llm_jobs: Arc<Mutex<HashMap<String, ImportLlmJobResult>>>,
    /// Merge-preview AI unify drafts (session-scoped; returned to the preview, never commentary).
    pub merge_unify_jobs: Arc<Mutex<HashMap<String, MergeUnifyJobResult>>>,
    pub cloud_llm_models: Arc<Mutex<HashMap<String, CachedCloudLlmModels>>>,
    pub cloud_llm_credentials: Arc<Mutex<HashMap<String, CachedCloudLlmCredentials>>>,
    pub cloud_sync_credentials: Arc<Mutex<HashMap<String, CachedCloudSyncCredentials>>>,
    /// Per-provider grant generation, bumped by connect and disconnect, so a token fetch that
    /// started before them cannot cache its stale result over theirs
    /// (`commands::sync::credential_cache_generation`).
    pub cloud_sync_grant_generations: Arc<Mutex<HashMap<String, u64>>>,
    /// The process-cached secrets vault (see [`CachedSecretsVault`]). This one mutex both serializes
    /// the read-modify-write of the single keychain item across the sync, cloud-LLM and PIN-lock
    /// subsystems that share it, and guards the in-memory copy that keeps the OS keychain from being
    /// re-read (and re-prompted) on every command. Held only around vault access, never across
    /// network calls.
    pub secrets_vault_cache: Arc<Mutex<CachedSecretsVault>>,
    /// In-flight OAuth handshakes keyed by provider; replaces the transient keychain items that the
    /// connect flow used to write for the CSRF state and PKCE verifier.
    pub pending_oauth: Arc<Mutex<HashMap<String, PendingOAuth>>>,
    /// Sync providers whose grant was rejected this session; persisted to the connection markers by
    /// the next status query (`commands::sync::reconnect_flags`).
    pub cloud_sync_providers_needing_reconnect: Arc<Mutex<BTreeSet<String>>>,
    /// Serializes cloud sync passes. Separate from `book` so no UI command contends on it;
    /// `try_lock()` gives "only one sync at a time, coalesce overlaps" for free.
    pub sync_lock: Arc<Mutex<()>>,
    /// Debounce counter for auto-sync triggered by `note_editing_finished`. Each call increments
    /// this; the spawned task checks it after a delay and skips if a newer call has since arrived,
    /// so rapid note navigation collapses into a single trailing sync.
    pub sync_debounce_gen: Arc<AtomicU64>,
    /// The latest unanswered mass-deletion refusal per provider and book: background auto-sync
    /// emits only a changed one, and the Settings sync panel shows it as "sync paused".
    pub pending_mass_deletion_refusals: PendingMassDeletionRefusals,
    /// Running search API server instance, if enabled. `None` when the API is off. An async
    /// mutex because a restart holds it across awaiting the old server's shutdown, which keeps
    /// two concurrent toggles from racing for the port.
    pub search_api_server: tokio::sync::Mutex<Option<ServerHandle>>,
    /// In-memory PIN-lock session for the currently open book (privacy-security.md
    /// "PIN-Locked Notes"). Process-only — never persisted — and cleared whenever the open book
    /// changes (see `open_book`/`create_book_in_parent`).
    /// Shared (`Arc`) so a queued local generation can look the key up when the lane picks the
    /// job up, not when it was queued (`local_ai::PinKeySource`).
    pub pin_session: Arc<Mutex<PinSession>>,
    /// Device-local note opens for the Notebox badges, with its own lock so recording an open
    /// never waits for the book.
    pub note_open_history: NoteOpenHistoryRegistry,
    /// Reopenings the quick status command made this session, for their toast's Undo
    /// (`syllepsis_core::app::tasks::reopening_undo`). Memory only: an Undo outlives no restart.
    pub task_reopening_undos: Mutex<syllepsis_core::app::tasks::TaskReopeningUndos>,
}

impl AppState {
    pub fn new() -> Self {
        AppState {
            book: Arc::new(Mutex::new(None)),
            graph_corpus: Mutex::new(None),
            search_cache: SearchCorpusCache::default(),
            file_watcher: Mutex::new(None),
            local_ai: LocalAiWorker::new(),
            model_provisioner: Default::default(),
            llm_jobs: Arc::new(Mutex::new(HashMap::new())),
            import_llm_jobs: Arc::new(Mutex::new(HashMap::new())),
            merge_unify_jobs: Arc::new(Mutex::new(HashMap::new())),
            cloud_llm_models: Arc::new(Mutex::new(HashMap::new())),
            cloud_llm_credentials: Arc::new(Mutex::new(HashMap::new())),
            cloud_sync_credentials: Arc::new(Mutex::new(HashMap::new())),
            cloud_sync_grant_generations: Arc::new(Mutex::new(HashMap::new())),
            secrets_vault_cache: Arc::new(Mutex::new(CachedSecretsVault::default())),
            pending_oauth: Arc::new(Mutex::new(HashMap::new())),
            cloud_sync_providers_needing_reconnect: Arc::new(Mutex::new(BTreeSet::new())),
            sync_lock: Arc::new(Mutex::new(())),
            sync_debounce_gen: Arc::new(AtomicU64::new(0)),
            pending_mass_deletion_refusals: PendingMassDeletionRefusals::default(),
            search_api_server: tokio::sync::Mutex::new(None),
            pin_session: Arc::new(Mutex::new(PinSession::new())),
            note_open_history: NoteOpenHistoryRegistry::default(),
            task_reopening_undos: Mutex::default(),
        }
    }

    /// Compatibility hook for command paths that previously owned a separate LLM cache. The
    /// serial local-AI worker now keys and switches its own runtime.
    pub fn invalidate_llm_service(&self) {}

    /// Drop what derived caches hold for `scope`. The search cache refreshes just the named notes;
    /// the graph corpus has no per-note granularity, so it is dropped either way (its results are
    /// also keyed by a corpus fingerprint, so a stale entry could never be served).
    ///
    /// Callers pass `Notes` for saves and sidecar writes, and `All` for sync, categories, config,
    /// PIN changes and book switches. Note writes through the open book's store also reach the
    /// search cache by the store's change log, so a missed call cannot leave a gated note cached.
    pub fn invalidate_derived_caches(&self, scope: CacheScope) {
        *self.graph_corpus.lock().unwrap() = None;
        // `All` covers relock, book close and memory trim: cached search text goes with the rest.
        if scope == CacheScope::All {
            self.local_ai.clear_query_embedding_cache();
        }
        self.search_cache.invalidate(scope);
    }

    /// Install `book` as the open book, or close the open book with `None`. Every open, create,
    /// import and close goes through here so the note open history always follows the open book;
    /// it switches under the book lock (the documented lock order), so no recorded open can land
    /// in the previous book's history.
    #[track_caller]
    pub fn replace_open_book(&self, book: Option<Book>) {
        let mut open_book = lock_book(&self.book);
        match &book {
            Some(book) => self.note_open_history.set_open_book(&book.metadata.book_id),
            None => self.note_open_history.clear_open_book(),
        }
        *open_book = book;
    }

    /// Graph analysis for the open book, reusing the result for an unchanged corpus and request
    /// (see `GRAPH_RESULTS_CACHED_PER_CORPUS`).
    pub fn analyze_graph(
        &self,
        request: &GraphAnalysisRequest,
    ) -> Result<GraphAnalysisResult, String> {
        let request_key = serde_json::to_string(request).map_err(|error| error.to_string())?;
        let corpus = {
            let book_guard = lock_book(&self.book);
            let book = book_guard
                .as_ref()
                .ok_or_else(|| "no book is open".to_string())?;
            let fingerprint =
                current_corpus_fingerprint(book).map_err(|error| error.to_string())?;
            let mut cached = self.graph_corpus.lock().unwrap();
            if cached.as_ref().map(|entry| entry.fingerprint.as_str()) != Some(fingerprint.as_str())
            {
                let corpus =
                    Arc::new(SemanticGraphCorpus::build(book).map_err(|error| error.to_string())?);
                *cached = Some(CachedGraphCorpus {
                    fingerprint,
                    corpus,
                    results_by_request: HashMap::new(),
                });
            }
            let entry = cached.as_ref().expect("graph corpus was initialized");
            if let Some(result) = entry.results_by_request.get(&request_key) {
                return Ok(result.as_ref().clone());
            }
            Arc::clone(&entry.corpus)
        };
        // Analysis (UMAP, clustering) runs without any lock held.
        let result = Arc::new(corpus.analyze(request).map_err(|error| error.to_string())?);
        let mut cached = self.graph_corpus.lock().unwrap();
        // Store only if the corpus was not replaced or invalidated while this ran.
        if let Some(entry) = cached
            .as_mut()
            .filter(|entry| entry.fingerprint == corpus.fingerprint())
        {
            if entry.results_by_request.len() >= GRAPH_RESULTS_CACHED_PER_CORPUS {
                entry.results_by_request.clear();
            }
            entry
                .results_by_request
                .insert(request_key, Arc::clone(&result));
        }
        Ok(result.as_ref().clone())
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Machine-local model root shared by all books. This is deliberately outside the synced book.
pub fn models_root_from_app_data(app_data_dir: &Path) -> PathBuf {
    std::env::var_os(MODEL_CACHE_ENV_VAR)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| app_data_dir.join("models"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn cached_graph_result_count(state: &AppState) -> usize {
        state
            .graph_corpus
            .lock()
            .unwrap()
            .as_ref()
            .map_or(0, |entry| entry.results_by_request.len())
    }

    /// The import, cloud-download and delete commands open or close the book outside
    /// `commands/book.rs`; they all go through `replace_open_book`, which must move the open
    /// history along with the book.
    #[test]
    fn replacing_the_open_book_switches_and_clears_the_note_open_history() {
        let directory = tempfile::tempdir().unwrap();
        let first = Book::create(directory.path().join("first"), "First").unwrap();
        let second = Book::create(directory.path().join("second"), "Second").unwrap();
        let second_book_id = second.metadata.book_id.clone();
        let first_book_id = first.metadata.book_id.clone();
        let note_id = "note-a-01jh5k3q2x9y8w7v6t5s4r3q2p";
        let note_ulid = "01jh5k3q2x9y8w7v6t5s4r3q2p";
        let state = AppState::new();
        let now = chrono::Utc::now();
        let window = chrono::Duration::days(30);
        let opens_in = |book_id: &str| {
            state
                .note_open_history
                .read_for_book(
                    book_id,
                    30,
                    now,
                    |_| None,
                    |history| history.opens_within(note_ulid, now, window),
                )
                .unwrap()
        };

        state.replace_open_book(Some(first));
        state.replace_open_book(Some(second));
        state
            .note_open_history
            .record_open_in_open_book(note_id, now)
            .unwrap();
        assert_eq!(opens_in(&second_book_id), 1);
        assert_eq!(opens_in(&first_book_id), 0);

        state.replace_open_book(None);
        assert!(lock_book(&state.book).is_none());
        assert!(state
            .note_open_history
            .record_open_in_open_book(note_id, now)
            .is_err());
    }

    #[test]
    fn graph_results_are_reused_for_an_unchanged_corpus_until_invalidated() {
        let directory = tempfile::tempdir().unwrap();
        let book = Book::create(directory.path().join("book"), "Graph").unwrap();
        let mut note = book
            .new_note(syllepsis_core::model::ObjectType::Note, "Graph node")
            .unwrap();
        note.body = "node body".into();
        syllepsis_core::storage::NoteStore::write_note(&book.store, &note).unwrap();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);
        let request = GraphAnalysisRequest::default();

        let first = state.analyze_graph(&request).unwrap();
        assert_eq!(cached_graph_result_count(&state), 1);
        let second = state.analyze_graph(&request).unwrap();
        assert_eq!(first, second);
        assert_eq!(cached_graph_result_count(&state), 1);

        state.invalidate_derived_caches(CacheScope::All);
        assert_eq!(cached_graph_result_count(&state), 0);
    }

    #[test]
    fn models_root_prefers_explicit_cache_env_var() {
        let _guard = ENV_LOCK.lock().unwrap();
        let app_data_dir = Path::new("/tmp/syllepsis-app-data");
        std::env::set_var(MODEL_CACHE_ENV_VAR, "/tmp/syllepsis-model-cache");

        let root = models_root_from_app_data(app_data_dir);

        std::env::remove_var(MODEL_CACHE_ENV_VAR);
        assert_eq!(root, PathBuf::from("/tmp/syllepsis-model-cache"));
    }

    #[test]
    fn models_root_uses_app_data_when_env_var_is_absent() {
        let _guard = ENV_LOCK.lock().unwrap();
        let app_data_dir = Path::new("/tmp/syllepsis-app-data");
        std::env::remove_var(MODEL_CACHE_ENV_VAR);

        let root = models_root_from_app_data(app_data_dir);

        assert_eq!(root, app_data_dir.join("models"));
    }
}
