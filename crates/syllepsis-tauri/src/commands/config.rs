//! Read and update the open book's operational config (`_config.yaml`).
//!
//! Each updater replaces a whole sub-config. Because the config types use `#[serde(default)]`,
//! the frontend must send the *complete* sub-config object it read from `get_book_config` —
//! omitted fields fall back to type defaults, not the on-disk value.
//!
//! Every updater also takes the `book_id` and `config_revision` the form was loaded with. A save
//! meant for a book that is no longer open is refused (`OtherBookOpen`): two books with
//! byte-identical configs share a revision, so the revision alone cannot tell them apart. The save re-reads
//! `_config.yaml` and is refused with `ConfigCommandError::StaleConfig` when the file changed since
//! (a hand edit, a sync pull): a stale whole-section assignment would silently undo that edit.
//! Rejected, not merged; the UI swaps in the returned config and asks the user to re-apply.
//!
//! The `_impl` helpers take `&AppState` (not `tauri::State`) so they can be unit-tested against a
//! real `AppState` holding a temp `Book`.

use tauri::{AppHandle, State};

use syllepsis_core::config::{
    CleanupConfig, Config, EmbeddingConfig, LlmConfig, PrivacyConfig, PublishConfig, SearchConfig,
    SyncConfig,
};
use syllepsis_core::onnx::{self, ModelKind};

use super::config_dto::{BookConfigDto, ConfigCommandError, ConfigSaveExpectation};
use crate::book_lock::{lock_book, with_book_on_worker};
use crate::state::{AppState, CacheScope};

type ConfigCommandResult = Result<BookConfigDto, ConfigCommandError>;

/// Return the open book's full config and its revision, or an error if no book is open.
#[tauri::command]
pub async fn get_book_config(app_handle: AppHandle) -> Result<BookConfigDto, String> {
    // Off the main thread: views call this on open, often while a whole-book scan holds the lock.
    with_book_on_worker(app_handle, |_, _, book| Ok(BookConfigDto::of_book(book))).await
}

#[tauri::command]
pub fn update_privacy_config(
    state: State<AppState>,
    privacy: PrivacyConfig,
    expected_book_id: String,
    expected_config_revision: String,
) -> ConfigCommandResult {
    let expected = ConfigSaveExpectation::new(&expected_book_id, &expected_config_revision);
    update_privacy_config_impl(&state, privacy, expected)
}

#[tauri::command]
pub fn update_sync_config(
    state: State<AppState>,
    sync: SyncConfig,
    expected_book_id: String,
    expected_config_revision: String,
) -> ConfigCommandResult {
    let expected = ConfigSaveExpectation::new(&expected_book_id, &expected_config_revision);
    update_sync_config_impl(&state, sync, expected)
}

#[tauri::command]
pub fn update_publish_config(
    state: State<AppState>,
    mut publish: PublishConfig,
    expected_book_id: String,
    expected_config_revision: String,
) -> ConfigCommandResult {
    let expected = ConfigSaveExpectation::new(&expected_book_id, &expected_config_revision);
    publish.normalize();
    update_book_config(&state, expected, |config| config.publish = publish, false)
}

#[tauri::command]
pub fn update_search_config(
    state: State<AppState>,
    search: SearchConfig,
    expected_book_id: String,
    expected_config_revision: String,
) -> ConfigCommandResult {
    let expected = ConfigSaveExpectation::new(&expected_book_id, &expected_config_revision);
    update_search_config_impl(&state, search, expected)
}

#[tauri::command]
pub fn update_cleanup_config(
    state: State<AppState>,
    cleanup: CleanupConfig,
    expected_book_id: String,
    expected_config_revision: String,
) -> ConfigCommandResult {
    let expected = ConfigSaveExpectation::new(&expected_book_id, &expected_config_revision);
    update_cleanup_config_impl(&state, cleanup, expected)
}

#[tauri::command]
pub fn update_llm_config(
    state: State<AppState>,
    llm: LlmConfig,
    expected_book_id: String,
    expected_config_revision: String,
) -> ConfigCommandResult {
    let expected = ConfigSaveExpectation::new(&expected_book_id, &expected_config_revision);
    update_llm_config_impl(&state, llm, expected)
}

#[tauri::command]
pub fn update_embedding_config(
    state: State<AppState>,
    embedding: EmbeddingConfig,
    expected_book_id: String,
    expected_config_revision: String,
) -> ConfigCommandResult {
    let expected = ConfigSaveExpectation::new(&expected_book_id, &expected_config_revision);
    update_embedding_config_impl(&state, embedding, expected)
}

// Each sub-config is range-checked (core `config::validation`) before it can reach disk: an
// unchecked `deletion_delay_days = 0` purged the whole Trash on the next book open. Only the
// replaced section is validated, so a hand-edited bad value elsewhere never blocks this save.

fn validation_failure(error: impl std::fmt::Display) -> ConfigCommandError {
    ConfigCommandError::failed(error.to_string())
}

fn update_privacy_config_impl(
    state: &AppState,
    privacy: PrivacyConfig,
    expected: ConfigSaveExpectation,
) -> ConfigCommandResult {
    privacy.validate().map_err(validation_failure)?;
    update_book_config(state, expected, |config| config.privacy = privacy, false)
}

fn update_sync_config_impl(
    state: &AppState,
    sync: SyncConfig,
    expected: ConfigSaveExpectation,
) -> ConfigCommandResult {
    sync.validate().map_err(validation_failure)?;
    update_book_config(state, expected, |config| config.sync = sync, false)
}

fn update_search_config_impl(
    state: &AppState,
    search: SearchConfig,
    expected: ConfigSaveExpectation,
) -> ConfigCommandResult {
    search.validate().map_err(validation_failure)?;
    update_book_config(state, expected, |config| config.search = search, false)
}

fn update_cleanup_config_impl(
    state: &AppState,
    cleanup: CleanupConfig,
    expected: ConfigSaveExpectation,
) -> ConfigCommandResult {
    cleanup.validate().map_err(validation_failure)?;
    update_book_config(state, expected, |config| config.cleanup = cleanup, false)
}

fn update_llm_config_impl(
    state: &AppState,
    llm: LlmConfig,
    expected: ConfigSaveExpectation,
) -> ConfigCommandResult {
    llm.validate().map_err(validation_failure)?;
    // Changing LLM config invalidates the cached provider so the next call rebuilds from it.
    update_book_config(state, expected, |config| config.llm = llm, true)
}

fn update_embedding_config_impl(
    state: &AppState,
    mut embedding: EmbeddingConfig,
    expected: ConfigSaveExpectation,
) -> ConfigCommandResult {
    embedding.migrate_legacy_model_id();
    embedding.validate().map_err(validation_failure)?;
    let manifest = onnx::builtin(&embedding.model_id).ok_or_else(|| {
        ConfigCommandError::failed(format!("unknown embedding model {}", embedding.model_id))
    })?;
    if manifest.kind != ModelKind::Embedding {
        return Err(ConfigCommandError::failed(format!(
            "model {} is not an embedding model",
            embedding.model_id
        )));
    }
    let requested_dimensions = embedding.matryoshka_dims.unwrap_or(manifest.hidden_size);
    if requested_dimensions == 0 || requested_dimensions > manifest.hidden_size {
        return Err(ConfigCommandError::failed(format!(
            "embedding dimensions must be between 1 and {}",
            manifest.hidden_size
        )));
    }
    if embedding.max_document_tokens > manifest.max_context_tokens {
        return Err(ConfigCommandError::failed(format!(
            "embedding.max_document_tokens must be at most {} for {}",
            manifest.max_context_tokens, manifest.id
        )));
    }
    if let Some(vision) = &manifest.vision {
        let budget = embedding.images.soft_token_budget;
        if !vision.allowed_soft_token_budgets.contains(&budget) {
            return Err(ConfigCommandError::failed(format!(
                "embedding.images.soft_token_budget must be one of {:?} for {}",
                vision.allowed_soft_token_budgets, manifest.id
            )));
        }
    }
    let updated = update_book_config(
        state,
        expected,
        |config| config.embedding = embedding,
        false,
    )?;
    state.invalidate_derived_caches(CacheScope::All);
    let guard = lock_book(&state.book);
    if let Some(book) = guard.as_ref() {
        let _ = state.local_ai.enqueue_all_stale(book, true);
    }
    Ok(updated)
}

/// What `get_book_config` returns, read from `state` (the tests' entry point; the command builds
/// the same DTO on a worker that already holds the lock).
#[cfg(test)]
fn get_book_config_impl(state: &AppState) -> Result<BookConfigDto, String> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    Ok(BookConfigDto::of_book(book))
}

/// Apply `mutate` to the config on disk and persist it, if the open book is the one the form was
/// loaded from and `_config.yaml` still holds the bytes of the expected revision (see
/// `Book::update_config_if_unchanged`). The live config changes only once the write succeeded, or,
/// on a stale revision, to the file's current contents. When `invalidate_llm` is true the cached
/// LLM service is dropped so it rebuilds from the new config.
fn update_book_config(
    state: &AppState,
    expected: ConfigSaveExpectation,
    mutate: impl FnOnce(&mut Config),
    invalidate_llm: bool,
) -> ConfigCommandResult {
    let outcome = {
        let mut guard = lock_book(&state.book);
        let book = guard
            .as_mut()
            .ok_or_else(|| ConfigCommandError::failed("no book is open"))?;
        if book.metadata.book_id != expected.book_id {
            return Err(ConfigCommandError::OtherBookOpen {
                message: "Not saved: these settings belong to a book that is no longer open."
                    .to_string(),
            });
        }
        match book.update_config_if_unchanged(expected.config_revision, mutate) {
            Ok(()) => Ok(BookConfigDto::of_book(book)),
            Err(error) => Err(ConfigCommandError::from_update_error(error, book)),
        }
    };
    match &outcome {
        Ok(_) => {
            if invalidate_llm {
                state.invalidate_llm_service();
            }
        }
        // The book just adopted the external edit (the watcher may not have yet): drop what was
        // derived from the old config, as the watcher does for an external config change.
        Err(ConfigCommandError::StaleConfig { .. }) => {
            state.invalidate_llm_service();
            state.invalidate_derived_caches(CacheScope::All);
        }
        Err(_) => {}
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::storage::Book;

    fn state_with_book(root: &std::path::Path) -> AppState {
        let book = Book::create(root, "Test Book").unwrap();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);
        state
    }

    #[test]
    fn get_book_config_errors_without_open_book() {
        let state = AppState::new();
        let error = get_book_config_impl(&state).unwrap_err();
        assert_eq!(error, "no book is open");
    }

    #[test]
    fn update_privacy_config_persists_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("book");
        let state = state_with_book(&root);

        let loaded = get_book_config_impl(&state).unwrap();
        let mut privacy = loaded.config.privacy.clone();
        privacy.unlock_delay_hours = 72;
        let returned = update_book_config(
            &state,
            loaded.save_expectation(),
            |config| config.privacy = privacy,
            false,
        )
        .unwrap()
        .config;
        assert_eq!(returned.privacy.unlock_delay_hours, 72);

        // Reopen from disk to confirm the update wrote the change.
        let reopened = Book::open(&root).unwrap();
        assert_eq!(reopened.config.privacy.unlock_delay_hours, 72);
    }

    #[test]
    fn update_llm_config_persists_provider_change() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("book");
        let state = state_with_book(&root);

        let loaded = get_book_config_impl(&state).unwrap();
        let mut llm = loaded.config.llm.clone();
        llm.provider = "anthropic".to_string();
        llm.max_new_tokens = 1024;
        let returned = update_book_config(
            &state,
            loaded.save_expectation(),
            |config| config.llm = llm,
            true,
        )
        .unwrap()
        .config;
        assert_eq!(returned.llm.provider, "anthropic");
        assert_eq!(returned.llm.max_new_tokens, 1024);

        let reopened = Book::open(&root).unwrap();
        assert_eq!(reopened.config.llm.provider, "anthropic");
    }

    #[test]
    fn a_settings_save_after_an_external_edit_of_the_same_section_is_refused_as_stale() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("book");
        let state = state_with_book(&root);
        let loaded = get_book_config_impl(&state).unwrap();
        let config_path = syllepsis_core::storage::layout::config_path(&root);
        let original_hours = loaded.config.privacy.confirmation_delay_hours;
        let edited = std::fs::read_to_string(&config_path).unwrap().replacen(
            &format!("confirmation_delay_hours: {original_hours}"),
            "confirmation_delay_hours: 77",
            1,
        );
        std::fs::write(&config_path, &edited).unwrap();

        let mut privacy = loaded.config.privacy.clone();
        privacy.unlock_delay_hours += 1;
        let error =
            update_privacy_config_impl(&state, privacy, loaded.save_expectation()).unwrap_err();

        let ConfigCommandError::StaleConfig { current } = error else {
            panic!("expected StaleConfig, got {error:?}");
        };
        assert_eq!(current.config.privacy.confirmation_delay_hours, 77);
        assert_ne!(current.config_revision, loaded.config_revision);
        assert_eq!(std::fs::read_to_string(&config_path).unwrap(), edited);
        // The live config is the file's now, so a reloaded Settings view saves on top of it.
        let live = get_book_config_impl(&state).unwrap();
        assert_eq!(live.config_revision, current.config_revision);
        assert_eq!(live.config.privacy.confirmation_delay_hours, 77);
        let serialized = serde_json::to_value(ConfigCommandError::StaleConfig {
            current: Box::new(live),
        })
        .unwrap();
        assert_eq!(serialized["kind"], "stale_config");
        assert_eq!(
            serialized["current"]["privacy"]["confirmation_delay_hours"],
            77
        );
        assert!(serialized["current"]["config_revision"].is_string());
    }

    #[test]
    fn an_unparseable_config_file_refuses_the_save_with_a_message() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("book");
        let state = state_with_book(&root);
        let loaded = get_book_config_impl(&state).unwrap();
        let config_path = syllepsis_core::storage::layout::config_path(&root);
        std::fs::write(&config_path, "search: {unclosed").unwrap();

        let error = update_search_config_impl(
            &state,
            loaded.config.search.clone(),
            loaded.save_expectation(),
        )
        .unwrap_err();

        // Typed, with the reason, so Settings shows the file-error banner without the watcher.
        let ConfigCommandError::UnparseableConfig {
            message,
            config_file_error,
        } = &error
        else {
            panic!("expected UnparseableConfig, got {error:?}");
        };
        assert!(message.contains("not overwritten"), "{message}");
        assert_eq!(
            get_book_config_impl(&state)
                .unwrap()
                .config_file_error
                .as_ref(),
            Some(config_file_error)
        );
        let serialized = serde_json::to_value(&error).unwrap();
        assert_eq!(serialized["kind"], "unparseable_config");
        assert_eq!(
            std::fs::read_to_string(&config_path).unwrap(),
            "search: {unclosed"
        );
    }

    #[test]
    fn a_save_meant_for_another_book_is_refused_even_when_the_revisions_match() {
        let dir = tempfile::tempdir().unwrap();
        let first_root = dir.path().join("first");
        let state = state_with_book(&first_root);
        let first_book_config = get_book_config_impl(&state).unwrap();
        let second_root = dir.path().join("second");
        *lock_book(&state.book) = Some(Book::create(&second_root, "Second Book").unwrap());
        let second_book_config = get_book_config_impl(&state).unwrap();
        // Default configs are byte-identical, so the revision check alone would let this through.
        assert_eq!(
            first_book_config.config_revision,
            second_book_config.config_revision
        );
        assert_ne!(first_book_config.book_id, second_book_config.book_id);
        let second_config_path = syllepsis_core::storage::layout::config_path(&second_root);
        let second_file_before = std::fs::read_to_string(&second_config_path).unwrap();

        let mut privacy = first_book_config.config.privacy.clone();
        privacy.unlock_delay_hours += 1;
        let error =
            update_privacy_config_impl(&state, privacy, first_book_config.save_expectation())
                .unwrap_err();

        assert!(
            matches!(error, ConfigCommandError::OtherBookOpen { .. }),
            "{error:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&second_config_path).unwrap(),
            second_file_before
        );
        assert_eq!(
            serde_json::to_value(&error).unwrap()["kind"],
            "other_book_open"
        );
    }
}

#[cfg(test)]
#[path = "tests_config_validation.rs"]
mod tests_config_validation;
