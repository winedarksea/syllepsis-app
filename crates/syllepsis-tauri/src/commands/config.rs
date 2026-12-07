//! Read and update the open book's operational config (`_config.yaml`).
//!
//! Each updater replaces a whole sub-config. Because the config types use `#[serde(default)]`,
//! the frontend must send the *complete* sub-config object it read from `get_book_config` —
//! omitted fields fall back to type defaults, not the on-disk value.
//!
//! Every updater also takes the `config_revision` the form was loaded with. The save re-reads
//! `_config.yaml` and is refused with `ConfigCommandError::StaleConfig` when the file changed since
//! (a hand edit, a sync pull): a stale whole-section assignment would silently undo that edit.
//! Rejected, not merged; the UI swaps in the returned config and asks the user to re-apply.
//!
//! The `_impl` helpers take `&AppState` (not `tauri::State`) so they can be unit-tested against a
//! real `AppState` holding a temp `Book`.

use tauri::State;

use syllepsis_core::config::{
    CleanupConfig, Config, EmbeddingConfig, LlmConfig, PrivacyConfig, PublishConfig, SearchConfig,
    SyncConfig,
};
use syllepsis_core::onnx::{self, ModelKind};

use super::config_dto::{BookConfigDto, ConfigCommandError};
use crate::book_lock::lock_book;
use crate::state::{AppState, CacheScope};

type ConfigCommandResult = Result<BookConfigDto, ConfigCommandError>;

/// Return the open book's full config and its revision, or an error if no book is open.
#[tauri::command]
pub fn get_book_config(state: State<AppState>) -> Result<BookConfigDto, String> {
    get_book_config_impl(&state)
}

#[tauri::command]
pub fn update_privacy_config(
    state: State<AppState>,
    privacy: PrivacyConfig,
    expected_config_revision: String,
) -> ConfigCommandResult {
    update_privacy_config_impl(&state, privacy, &expected_config_revision)
}

#[tauri::command]
pub fn update_sync_config(
    state: State<AppState>,
    sync: SyncConfig,
    expected_config_revision: String,
) -> ConfigCommandResult {
    update_sync_config_impl(&state, sync, &expected_config_revision)
}

#[tauri::command]
pub fn update_publish_config(
    state: State<AppState>,
    mut publish: PublishConfig,
    expected_config_revision: String,
) -> ConfigCommandResult {
    publish.normalize();
    update_book_config(
        &state,
        &expected_config_revision,
        |config| config.publish = publish,
        false,
    )
}

#[tauri::command]
pub fn update_search_config(
    state: State<AppState>,
    search: SearchConfig,
    expected_config_revision: String,
) -> ConfigCommandResult {
    update_search_config_impl(&state, search, &expected_config_revision)
}

#[tauri::command]
pub fn update_cleanup_config(
    state: State<AppState>,
    cleanup: CleanupConfig,
    expected_config_revision: String,
) -> ConfigCommandResult {
    update_cleanup_config_impl(&state, cleanup, &expected_config_revision)
}

#[tauri::command]
pub fn update_llm_config(
    state: State<AppState>,
    llm: LlmConfig,
    expected_config_revision: String,
) -> ConfigCommandResult {
    update_llm_config_impl(&state, llm, &expected_config_revision)
}

#[tauri::command]
pub fn update_embedding_config(
    state: State<AppState>,
    embedding: EmbeddingConfig,
    expected_config_revision: String,
) -> ConfigCommandResult {
    update_embedding_config_impl(&state, embedding, &expected_config_revision)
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
    expected_config_revision: &str,
) -> ConfigCommandResult {
    privacy.validate().map_err(validation_failure)?;
    update_book_config(
        state,
        expected_config_revision,
        |config| config.privacy = privacy,
        false,
    )
}

fn update_sync_config_impl(
    state: &AppState,
    sync: SyncConfig,
    expected_config_revision: &str,
) -> ConfigCommandResult {
    sync.validate().map_err(validation_failure)?;
    update_book_config(
        state,
        expected_config_revision,
        |config| config.sync = sync,
        false,
    )
}

fn update_search_config_impl(
    state: &AppState,
    search: SearchConfig,
    expected_config_revision: &str,
) -> ConfigCommandResult {
    search.validate().map_err(validation_failure)?;
    update_book_config(
        state,
        expected_config_revision,
        |config| config.search = search,
        false,
    )
}

fn update_cleanup_config_impl(
    state: &AppState,
    cleanup: CleanupConfig,
    expected_config_revision: &str,
) -> ConfigCommandResult {
    cleanup.validate().map_err(validation_failure)?;
    update_book_config(
        state,
        expected_config_revision,
        |config| config.cleanup = cleanup,
        false,
    )
}

fn update_llm_config_impl(
    state: &AppState,
    llm: LlmConfig,
    expected_config_revision: &str,
) -> ConfigCommandResult {
    llm.validate().map_err(validation_failure)?;
    // Changing LLM config invalidates the cached provider so the next call rebuilds from it.
    update_book_config(
        state,
        expected_config_revision,
        |config| config.llm = llm,
        true,
    )
}

fn update_embedding_config_impl(
    state: &AppState,
    mut embedding: EmbeddingConfig,
    expected_config_revision: &str,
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
    let updated = update_book_config(
        state,
        expected_config_revision,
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

fn get_book_config_impl(state: &AppState) -> Result<BookConfigDto, String> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    Ok(BookConfigDto::of_book(book))
}

/// Apply `mutate` to the config on disk and persist it, if `_config.yaml` still holds the bytes of
/// `expected_config_revision` (see `Book::update_config_if_unchanged`). The live config changes
/// only once the write succeeded, or, on a stale revision, to the file's current contents. When
/// `invalidate_llm` is true the cached LLM service is dropped so it rebuilds from the new config.
fn update_book_config(
    state: &AppState,
    expected_config_revision: &str,
    mutate: impl FnOnce(&mut Config),
    invalidate_llm: bool,
) -> ConfigCommandResult {
    let outcome = {
        let mut guard = lock_book(&state.book);
        let book = guard
            .as_mut()
            .ok_or_else(|| ConfigCommandError::failed("no book is open"))?;
        book.update_config_if_unchanged(expected_config_revision, mutate)
            .map(|()| BookConfigDto::of_book(book))
            .map_err(ConfigCommandError::from)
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
        Err(ConfigCommandError::Failed { .. }) => {}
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
        let mut privacy = loaded.config.privacy;
        privacy.unlock_delay_hours = 72;
        let returned = update_book_config(
            &state,
            &loaded.config_revision,
            |config| config.privacy = privacy,
            false,
        )
        .unwrap()
        .config;
        assert_eq!(returned.privacy.unlock_delay_hours, 72);

        // Reopen from disk to confirm `save_config` wrote the change.
        let reopened = Book::open(&root).unwrap();
        assert_eq!(reopened.config.privacy.unlock_delay_hours, 72);
    }

    #[test]
    fn update_llm_config_persists_provider_change() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("book");
        let state = state_with_book(&root);

        let loaded = get_book_config_impl(&state).unwrap();
        let mut llm = loaded.config.llm;
        llm.provider = "anthropic".to_string();
        llm.max_new_tokens = 1024;
        let returned = update_book_config(
            &state,
            &loaded.config_revision,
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
            update_privacy_config_impl(&state, privacy, &loaded.config_revision).unwrap_err();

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

        let error =
            update_search_config_impl(&state, loaded.config.search, &loaded.config_revision)
                .unwrap_err();

        assert!(
            matches!(&error, ConfigCommandError::Failed { message } if message.contains("not overwritten")),
            "{error:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&config_path).unwrap(),
            "search: {unclosed"
        );
    }
}

#[cfg(test)]
#[path = "tests_config_validation.rs"]
mod tests_config_validation;
