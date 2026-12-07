//! Read and update the open book's operational config (`_config.yaml`).
//!
//! Each updater replaces a whole sub-config and persists via `book.save_config()`. Because the
//! config types use `#[serde(default)]`, the frontend must send the *complete* sub-config object it
//! read from `get_book_config` — omitted fields fall back to type defaults, not the on-disk value.
//!
//! The `_impl` helpers take `&AppState` (not `tauri::State`) so they can be unit-tested against a
//! real `AppState` holding a temp `Book`.

use tauri::State;

use syllepsis_core::config::{
    CleanupConfig, Config, EmbeddingConfig, LlmConfig, PrivacyConfig, PublishConfig, SearchConfig,
    SyncConfig,
};
use syllepsis_core::onnx::{self, ModelKind};

use crate::book_lock::lock_book;
use crate::state::{AppState, CacheScope};

/// Return the open book's full config, or an error if no book is open.
#[tauri::command]
pub fn get_book_config(state: State<AppState>) -> Result<Config, String> {
    get_book_config_impl(&state)
}

#[tauri::command]
pub fn update_privacy_config(
    state: State<AppState>,
    privacy: PrivacyConfig,
) -> Result<Config, String> {
    update_privacy_config_impl(&state, privacy)
}

#[tauri::command]
pub fn update_sync_config(state: State<AppState>, sync: SyncConfig) -> Result<Config, String> {
    update_sync_config_impl(&state, sync)
}

#[tauri::command]
pub fn update_publish_config(
    state: State<AppState>,
    mut publish: PublishConfig,
) -> Result<Config, String> {
    publish.normalize();
    update_book_config(&state, |config| config.publish = publish, false)
}

#[tauri::command]
pub fn update_search_config(
    state: State<AppState>,
    search: SearchConfig,
) -> Result<Config, String> {
    update_search_config_impl(&state, search)
}

#[tauri::command]
pub fn update_cleanup_config(
    state: State<AppState>,
    cleanup: CleanupConfig,
) -> Result<Config, String> {
    update_cleanup_config_impl(&state, cleanup)
}

#[tauri::command]
pub fn update_llm_config(state: State<AppState>, llm: LlmConfig) -> Result<Config, String> {
    update_llm_config_impl(&state, llm)
}

#[tauri::command]
pub fn update_embedding_config(
    state: State<AppState>,
    embedding: EmbeddingConfig,
) -> Result<Config, String> {
    update_embedding_config_impl(&state, embedding)
}

// Each sub-config is range-checked (core `config::validation`) before it can reach disk: an
// unchecked `deletion_delay_days = 0` purged the whole Trash on the next book open. Only the
// replaced section is validated, so a hand-edited bad value elsewhere never blocks this save.

fn update_privacy_config_impl(state: &AppState, privacy: PrivacyConfig) -> Result<Config, String> {
    privacy.validate().map_err(|error| error.to_string())?;
    update_book_config(state, |config| config.privacy = privacy, false)
}

fn update_sync_config_impl(state: &AppState, sync: SyncConfig) -> Result<Config, String> {
    sync.validate().map_err(|error| error.to_string())?;
    update_book_config(state, |config| config.sync = sync, false)
}

fn update_search_config_impl(state: &AppState, search: SearchConfig) -> Result<Config, String> {
    search.validate().map_err(|error| error.to_string())?;
    update_book_config(state, |config| config.search = search, false)
}

fn update_cleanup_config_impl(state: &AppState, cleanup: CleanupConfig) -> Result<Config, String> {
    cleanup.validate().map_err(|error| error.to_string())?;
    update_book_config(state, |config| config.cleanup = cleanup, false)
}

fn update_llm_config_impl(state: &AppState, llm: LlmConfig) -> Result<Config, String> {
    llm.validate().map_err(|error| error.to_string())?;
    // Changing LLM config invalidates the cached provider so the next call rebuilds from it.
    update_book_config(state, |config| config.llm = llm, true)
}

fn update_embedding_config_impl(
    state: &AppState,
    mut embedding: EmbeddingConfig,
) -> Result<Config, String> {
    embedding.migrate_legacy_model_id();
    embedding.validate().map_err(|error| error.to_string())?;
    let manifest = onnx::builtin(&embedding.model_id)
        .ok_or_else(|| format!("unknown embedding model {}", embedding.model_id))?;
    if manifest.kind != ModelKind::Embedding {
        return Err(format!(
            "model {} is not an embedding model",
            embedding.model_id
        ));
    }
    let requested_dimensions = embedding.matryoshka_dims.unwrap_or(manifest.hidden_size);
    if requested_dimensions == 0 || requested_dimensions > manifest.hidden_size {
        return Err(format!(
            "embedding dimensions must be between 1 and {}",
            manifest.hidden_size
        ));
    }
    if embedding.max_document_tokens > manifest.max_context_tokens {
        return Err(format!(
            "embedding.max_document_tokens must be at most {} for {}",
            manifest.max_context_tokens, manifest.id
        ));
    }
    if let Some(vision) = &manifest.vision {
        let budget = embedding.images.soft_token_budget;
        if !vision.allowed_soft_token_budgets.contains(&budget) {
            return Err(format!(
                "embedding.images.soft_token_budget must be one of {:?} for {}",
                vision.allowed_soft_token_budgets, manifest.id
            ));
        }
    }
    let updated = update_book_config(state, |config| config.embedding = embedding, false)?;
    state.invalidate_derived_caches(CacheScope::All);
    let guard = lock_book(&state.book);
    if let Some(book) = guard.as_ref() {
        let _ = state.local_ai.enqueue_all_stale(book, true);
    }
    Ok(updated)
}

fn get_book_config_impl(state: &AppState) -> Result<Config, String> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    Ok(book.config.clone())
}

/// Apply `mutate` to a copy of the open book's config, persist it, and only then make it the live
/// config; on a failed save the in-memory config is left unchanged. When
/// `invalidate_llm` is true the cached LLM service is dropped so it rebuilds from the new config.
fn update_book_config(
    state: &AppState,
    mutate: impl FnOnce(&mut Config),
    invalidate_llm: bool,
) -> Result<Config, String> {
    let updated = {
        let mut guard = lock_book(&state.book);
        let book = guard
            .as_mut()
            .ok_or_else(|| "no book is open".to_string())?;
        // Mutate a copy and only keep it once it is on disk: mutating `book.config` in place
        // left a setting live in memory even when `save_config` failed. `save_config` writes
        // `book.config`, so swap the candidate in under the lock and restore on failure.
        let mut candidate = book.config.clone();
        mutate(&mut candidate);
        // The client sends whole sub-configs; unknown keys inside them stay the stored ones.
        candidate.restore_nested_unknown_keys_from(&book.config);
        let previous = std::mem::replace(&mut book.config, candidate);
        if let Err(error) = book.save_config() {
            book.config = previous;
            return Err(error.to_string());
        }
        book.config.clone()
    };
    if invalidate_llm {
        state.invalidate_llm_service();
    }
    Ok(updated)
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

        let mut privacy = get_book_config_impl(&state).unwrap().privacy;
        privacy.unlock_delay_hours = 72;
        let returned =
            update_book_config(&state, |config| config.privacy = privacy, false).unwrap();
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

        let mut llm = get_book_config_impl(&state).unwrap().llm;
        llm.provider = "anthropic".to_string();
        llm.max_new_tokens = 1024;
        let returned = update_book_config(&state, |config| config.llm = llm, true).unwrap();
        assert_eq!(returned.llm.provider, "anthropic");
        assert_eq!(returned.llm.max_new_tokens, 1024);

        let reopened = Book::open(&root).unwrap();
        assert_eq!(reopened.config.llm.provider, "anthropic");
    }
}

#[cfg(test)]
#[path = "tests_config_validation.rs"]
mod tests_config_validation;
