//! Config updaters reject out-of-range values and never leave an unsaved change live in memory.

use super::*;
use syllepsis_core::storage::Book;

fn state_with_book(root: &std::path::Path) -> AppState {
    let book = Book::create(root, "Test Book").unwrap();
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    state
}

fn live_config(state: &AppState) -> Config {
    get_book_config_impl(state).unwrap().config
}

fn live(state: &AppState) -> BookConfigDto {
    get_book_config_impl(state).unwrap()
}

#[test]
fn zero_deletion_delay_is_rejected_and_nothing_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let state = state_with_book(&root);
    let original_delay = live_config(&state).cleanup.deletion_delay_days;

    let mut cleanup = live_config(&state).cleanup;
    cleanup.deletion_delay_days = 0;
    let error =
        update_cleanup_config_impl(&state, cleanup, live(&state).save_expectation()).unwrap_err();

    assert!(
        error.to_string().contains("cleanup.deletion_delay_days"),
        "{error}"
    );
    assert_eq!(
        live_config(&state).cleanup.deletion_delay_days,
        original_delay
    );
    let reopened = Book::open(&root).unwrap();
    assert_eq!(reopened.config.cleanup.deletion_delay_days, original_delay);
}

#[test]
fn zero_default_vanish_days_and_overflowing_values_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let state = state_with_book(&dir.path().join("book"));

    let mut cleanup = live_config(&state).cleanup;
    cleanup.default_vanish_days = 0;
    assert!(update_cleanup_config_impl(&state, cleanup, live(&state).save_expectation()).is_err());

    let mut cleanup = live_config(&state).cleanup;
    cleanup.default_vanish_days = u32::MAX;
    assert!(update_cleanup_config_impl(&state, cleanup, live(&state).save_expectation()).is_err());

    let mut search = live_config(&state).search;
    search.result_limit = 0;
    assert!(update_search_config_impl(&state, search, live(&state).save_expectation()).is_err());

    let mut llm = live_config(&state).llm;
    llm.max_new_tokens = 0;
    assert!(update_llm_config_impl(&state, llm, live(&state).save_expectation()).is_err());

    let mut sync = live_config(&state).sync;
    sync.external_edit_skew_secs = -5;
    assert!(update_sync_config_impl(&state, sync, live(&state).save_expectation()).is_err());

    let mut embedding = live_config(&state).embedding;
    embedding.matryoshka_dims = Some(0);
    assert!(
        update_embedding_config_impl(&state, embedding, live(&state).save_expectation()).is_err()
    );
}

#[test]
fn document_token_budget_is_capped_at_the_model_context() {
    let dir = tempfile::tempdir().unwrap();
    let state = state_with_book(&dir.path().join("book"));
    let context = syllepsis_core::onnx::builtin(syllepsis_core::onnx::EMBEDDINGGEMMA_ID)
        .unwrap()
        .max_context_tokens;

    let mut embedding = live_config(&state).embedding;
    embedding.max_document_tokens = context * 2;
    let error = update_embedding_config_impl(&state, embedding, live(&state).save_expectation())
        .unwrap_err();
    assert!(error.to_string().contains("max_document_tokens"), "{error}");

    let mut embedding = live_config(&state).embedding;
    embedding.max_document_tokens = context;
    let returned =
        update_embedding_config_impl(&state, embedding, live(&state).save_expectation()).unwrap();
    assert_eq!(returned.config.embedding.max_document_tokens, context);
}

#[test]
fn image_budget_must_be_one_the_model_allows() {
    let dir = tempfile::tempdir().unwrap();
    let state = state_with_book(&dir.path().join("book"));

    let mut embedding = live_config(&state).embedding;
    embedding.images.soft_token_budget = 300;
    let error = update_embedding_config_impl(&state, embedding, live(&state).save_expectation())
        .unwrap_err();
    assert!(error.to_string().contains("soft_token_budget"), "{error}");

    for budget in [70, 140, 280, 560, 1120] {
        let mut embedding = live_config(&state).embedding;
        embedding.images.soft_token_budget = budget;
        let returned =
            update_embedding_config_impl(&state, embedding, live(&state).save_expectation())
                .unwrap();
        assert_eq!(returned.config.embedding.images.soft_token_budget, budget);
    }
}

#[test]
fn zero_confirmation_delay_is_accepted_because_it_means_immediate() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let state = state_with_book(&root);

    let mut privacy = live_config(&state).privacy;
    privacy.confirmation_delay_hours = 0;
    privacy.pin_idle_relock_minutes = 0;
    let returned = update_privacy_config_impl(&state, privacy, live(&state).save_expectation())
        .unwrap()
        .config;

    assert_eq!(returned.privacy.confirmation_delay_hours, 0);
    let reopened = Book::open(&root).unwrap();
    assert_eq!(reopened.config.privacy.confirmation_delay_hours, 0);
}

#[test]
fn failed_save_leaves_the_live_config_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let state = state_with_book(&root);
    let original_unlock_delay = live_config(&state).privacy.unlock_delay_hours;

    // A non-empty directory where `_config.yaml` belongs makes the atomic rename fail.
    let config_path = syllepsis_core::storage::layout::config_path(&root);
    std::fs::remove_file(&config_path).unwrap();
    std::fs::create_dir(&config_path).unwrap();
    std::fs::write(config_path.join("blocker"), b"x").unwrap();

    let mut privacy = live_config(&state).privacy;
    privacy.unlock_delay_hours = original_unlock_delay + 48;
    assert!(update_privacy_config_impl(&state, privacy, live(&state).save_expectation()).is_err());

    assert_eq!(
        live_config(&state).privacy.unlock_delay_hours,
        original_unlock_delay
    );
}
