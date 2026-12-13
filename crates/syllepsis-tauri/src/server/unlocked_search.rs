//! Search for the REST and MCP surfaces with the book mutex released while the query embeds.
//!
//! The query embedding queues behind other local-AI work (a long local generation included).
//! Holding the book mutex through that wait stalled every book command in the app, so this
//! mirrors the in-app `commands::search::search`: snapshot the roots, embed unlocked, re-lock and
//! search only if the same book is still open.

use std::path::PathBuf;
use std::sync::Mutex;

use syllepsis_core::{
    app::query::withhold_categories_from_api_search,
    app::search::search_with_query_embedding,
    app::search_cache::SearchCorpusCache,
    embeddings::Embedding,
    error::CoreResult,
    search::{SearchFilter, SearchResults},
    storage::Book,
};

use super::api_search_hit::{api_search_hits, ApiSearchHit};
use crate::book_lock::lock_book;
use crate::state::AppState;

/// Why an API search produced no results.
pub(crate) enum ApiSearchFailure {
    NoBookOpen,
    /// Another book was opened while the query embedded; its notes must not answer this query.
    BookChangedDuringSearch,
    Search(String),
}

impl ApiSearchFailure {
    pub(crate) fn message(&self) -> String {
        match self {
            ApiSearchFailure::NoBookOpen => "no book is open".to_string(),
            ApiSearchFailure::BookChangedDuringSearch => {
                "the open book changed while the search was running".to_string()
            }
            ApiSearchFailure::Search(message) => message.clone(),
        }
    }
}

/// Default-filter search of the open book (the filter keeps gated notes out, as for every
/// served read), as the first `max_hits` API hits. Blocking: call from a blocking worker.
pub(crate) fn search_open_book_for_api(
    state: &AppState,
    query: &str,
    max_hits: usize,
) -> Result<Vec<ApiSearchHit>, ApiSearchFailure> {
    search_with_book_released_while_embedding(
        &state.book,
        &state.search_cache,
        query,
        |book_root, models_root| {
            state
                .local_ai
                .submit_query_for_roots(book_root, models_root, query.to_string())
                .ok()
        },
        |book, results| Ok(api_search_hits(book, &results, max_hits)),
    )
}

/// The lock dance, with the embedder injected so tests can observe the mutex mid-embed.
/// `embed_query` gets the book and models roots; `None` (no model, or the lane is down) still
/// runs exact + BM25. `finish` shapes the gated results while the same book is still locked, so
/// anything it reads from the book (a hit's source) comes from the book that answered.
pub(crate) fn search_with_book_released_while_embedding<T>(
    book_mutex: &Mutex<Option<Book>>,
    search_cache: &SearchCorpusCache,
    query: &str,
    embed_query: impl FnOnce(PathBuf, PathBuf) -> Option<Embedding>,
    finish: impl FnOnce(&Book, SearchResults) -> CoreResult<T>,
) -> Result<T, ApiSearchFailure> {
    let (book_root, models_root) = {
        let guard = lock_book(book_mutex);
        let book = guard.as_ref().ok_or(ApiSearchFailure::NoBookOpen)?;
        (book.root.clone(), book.models_root().map(PathBuf::from))
    };
    let query_embedding =
        models_root.and_then(|models_root| embed_query(book_root.clone(), models_root));
    let guard = lock_book(book_mutex);
    let book = guard.as_ref().ok_or(ApiSearchFailure::NoBookOpen)?;
    if book.root != book_root {
        return Err(ApiSearchFailure::BookChangedDuringSearch);
    }
    let mut results = search_with_query_embedding(
        book,
        search_cache,
        query,
        &SearchFilter::default(),
        query_embedding.as_ref(),
    )
    .map_err(|error| ApiSearchFailure::Search(error.to_string()))?;
    withhold_categories_from_api_search(book, &mut results)
        .map_err(|error| ApiSearchFailure::Search(error.to_string()))?;
    finish(book, results).map_err(|error| ApiSearchFailure::Search(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::model::ObjectType;

    fn open_book_with_models_root(
        directory: &tempfile::TempDir,
        title: &str,
    ) -> Mutex<Option<Book>> {
        let book = Book::create(directory.path(), title)
            .unwrap()
            .with_models_root(directory.path().join("models"));
        let mut note = book.new_note(ObjectType::Note, "alpha").unwrap();
        note.body = "alpha body".into();
        book.save_note(&note).unwrap();
        Mutex::new(Some(book))
    }

    #[test]
    fn api_search_releases_the_book_lock_while_the_query_embeds() {
        let directory = tempfile::tempdir().unwrap();
        let book_mutex = open_book_with_models_root(&directory, "Book");
        let mut embedder_ran = false;
        let results = search_with_book_released_while_embedding(
            &book_mutex,
            &SearchCorpusCache::default(),
            "alpha",
            |_, _| {
                embedder_ran = true;
                assert!(
                    book_mutex.try_lock().is_ok(),
                    "the book mutex must be free while the query embeds"
                );
                None
            },
            |_, results| Ok(results),
        )
        .unwrap_or_else(|failure| panic!("{}", failure.message()));
        assert!(embedder_ran);
        assert_eq!(results.hits[0].title, "alpha");
    }

    #[test]
    fn api_search_hits_do_not_name_a_hidden_category() {
        let directory = tempfile::tempdir().unwrap();
        let book_mutex = open_book_with_models_root(&directory, "Book");
        {
            let guard = book_mutex.lock().unwrap();
            let book = guard.as_ref().unwrap();
            let mut note = book.new_note(ObjectType::Note, "draft").unwrap();
            note.body = "alpha draft".into();
            note.categories = vec!["drafts".into(), "garden".into()];
            book.save_note(&note).unwrap();
            syllepsis_core::app::lifecycle::set_category_hidden(book, "drafts", true).unwrap();
        }
        let results = search_with_book_released_while_embedding(
            &book_mutex,
            &SearchCorpusCache::default(),
            "draft",
            |_, _| None,
            |_, results| Ok(results),
        )
        .unwrap_or_else(|failure| panic!("{}", failure.message()));
        let hit = results
            .hits
            .iter()
            .find(|hit| hit.title == "draft")
            .unwrap();
        assert_eq!(hit.categories, vec!["garden".to_string()]);
        assert!(results
            .facets
            .iter()
            .all(|facet| facet.category != "drafts"));
    }

    #[test]
    fn api_search_refuses_when_another_book_opened_during_the_embed() {
        let first_directory = tempfile::tempdir().unwrap();
        let second_directory = tempfile::tempdir().unwrap();
        let book_mutex = open_book_with_models_root(&first_directory, "First");
        let outcome = search_with_book_released_while_embedding(
            &book_mutex,
            &SearchCorpusCache::default(),
            "alpha",
            |_, _| {
                let replacement = open_book_with_models_root(&second_directory, "Second")
                    .into_inner()
                    .unwrap();
                *book_mutex.lock().unwrap() = replacement;
                None
            },
            |_, results| Ok(results),
        );
        assert!(matches!(
            outcome,
            Err(ApiSearchFailure::BookChangedDuringSearch)
        ));
    }
}
