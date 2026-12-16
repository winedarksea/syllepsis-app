//! [`SearchCorpusCache`]: one built [`SearchEngine`] for the open book's default (`Active`) search
//! corpus, shared by search, the related carousel and diagnostics, and refreshed note by note.
//!
//! Before this, every related-notes call (on every note open) reread and parsed the whole book and
//! rebuilt BM25. Now a call reuses the cached engine unless something changed:
//! - notes written or removed through the book's store are picked up from its change log
//!   ([`StoreChangeLog`](crate::storage::store_change_log::StoreChangeLog)), so an in-process save
//!   that makes a note private can never leave it in the corpus, even if no caller invalidated;
//! - changes the store cannot see (embedding sidecars from the worker, edits by other programs) come
//!   in through [`invalidate`](SearchCorpusCache::invalidate);
//! - a different book root, search/embedding config, or category privacy flags rebuild everything,
//!   checked on every call because a category flag can gate many notes at once.
//!
//! Dirty notes are reread with `read_note_if_exists` and run through the same corpus gate as a full
//! build ([`CategoryPrivacyFlags::note_is_searchable_in`]), so a note that became gated drops out.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use crate::embeddings::{load_embedding_corpus, NoteVectors};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Note, NoteVisibility};
use crate::search::{CategoryPrivacyFlags, SearchEngine};
use crate::storage::store_change_log::{StoreChangeCursor, StoreChangesSince};
use crate::storage::{Book, NoteStore};

use overlap::OverlapCacheEntry;
pub use overlap::{CorpusMembership, DiagnosticsJob, OverlapQueryJob};

#[path = "search_cache_overlap.rs"]
mod overlap;

pub use placement::PlacementSuggestionJob;

#[path = "search_cache_placement.rs"]
mod placement;

pub use import_duplicates::{ImportDuplicateCheckJob, ImportDuplicateQueryEmbeddings};

#[path = "search_cache_import_duplicates.rs"]
mod import_duplicates;

#[path = "search_cache_import_repeats.rs"]
mod import_repeats;
pub use import_repeats::RepeatedNotePair;

use notebox_badges::NoteboxBadgeIndex;

use search_index::CachedSearchIndex;

#[path = "search_cache_index.rs"]
mod search_index;

#[path = "search_cache_notebox_badges.rs"]
mod notebox_badges;

/// What changed, for [`SearchCorpusCache::invalidate`] (and the Tauri shell's
/// `invalidate_derived_caches`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheScope {
    /// These notes, by ulid (a note's file or its embedding sidecar changed).
    Notes(Vec<String>),
    /// Anything may have changed: sync, categories, config, PIN lock state, book switch.
    All,
}

impl CacheScope {
    pub fn note(id: &NoteId) -> CacheScope {
        CacheScope::Notes(vec![id.ulid().to_string()])
    }

    /// Scope for full note id strings (`{type}-{slug}-{ulid}`). An id that does not parse cannot
    /// name a cached note, so the scope widens to [`All`](CacheScope::All).
    pub fn for_note_ids<'a>(note_ids: impl IntoIterator<Item = &'a str>) -> CacheScope {
        let mut note_ulids = Vec::new();
        for note_id in note_ids {
            match NoteId::parse(note_id) {
                Ok(parsed) => note_ulids.push(parsed.ulid().to_string()),
                Err(_) => return CacheScope::All,
            }
        }
        CacheScope::Notes(note_ulids)
    }
}

/// Distinguishes this process's generations from those an earlier run wrote into
/// `_derived/search.sqlite`, whose counters started at the same numbers.
static PROCESS_GENERATION_NONCE: LazyLock<String> =
    LazyLock::new(|| ulid::Ulid::new().to_string().to_lowercase());
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

/// A built engine and the generation that names its content.
pub struct CachedSearchEngine {
    engine: SearchEngine,
    generation: String,
}

impl CachedSearchEngine {
    fn new(engine: SearchEngine) -> CachedSearchEngine {
        let counter = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        CachedSearchEngine {
            engine,
            generation: format!("{}-{counter}", *PROCESS_GENERATION_NONCE),
        }
    }

    pub fn engine(&self) -> &SearchEngine {
        &self.engine
    }

    /// Changes whenever the engine's content does, and is never reused, so the SQLite index can
    /// skip a rewrite when it already holds this generation.
    pub fn generation(&self) -> &str {
        &self.generation
    }
}

struct CachedSearchCorpus {
    book_root: PathBuf,
    store_cursor: StoreChangeCursor,
    config_key: String,
    category_privacy: CategoryPrivacyFlags,
    snapshot: Arc<CachedSearchEngine>,
    /// Shingles, overlap scan and book positions, updated with the same dirty notes.
    overlap: OverlapCacheEntry,
    /// Links and metadata for the Notebox badges, updated with the same dirty notes.
    notebox_badges: NoteboxBadgeIndex,
}

#[derive(Default)]
struct SearchCorpusCacheState {
    cached: Option<CachedSearchCorpus>,
    pending_note_ulids: BTreeSet<String>,
    pending_rebuild_all: bool,
    external_changes_unwatched: bool,
}

#[derive(Default)]
pub struct SearchCorpusCache {
    state: Mutex<SearchCorpusCacheState>,
    /// Its own lock, taken after (never inside) `state`, so SQLite work never blocks a related
    /// notes call that only needs the engine.
    search_index: Mutex<Option<CachedSearchIndex>>,
}

impl SearchCorpusCache {
    /// The `Active`-visibility engine for `book`, refreshed for whatever changed since last call.
    pub fn engine(&self, book: &Book) -> CoreResult<Arc<CachedSearchEngine>> {
        Ok(self.engine_and_category_privacy(book)?.0)
    }

    /// [`engine`](Self::engine) plus the category privacy flags this call just read for it, so a
    /// search can filter facets without scanning the category files a second time.
    pub fn engine_and_category_privacy(
        &self,
        book: &Book,
    ) -> CoreResult<(Arc<CachedSearchEngine>, CategoryPrivacyFlags)> {
        let state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_ref()
            .expect("refreshed state holds a corpus");
        Ok((
            Arc::clone(&cached.snapshot),
            cached.category_privacy.clone(),
        ))
    }

    /// The locked state with `cached` refreshed for whatever changed since the last call.
    fn refreshed_state(&self, book: &Book) -> CoreResult<MutexGuard<'_, SearchCorpusCacheState>> {
        let mut state = self.lock_state();
        let config_key = search_cache_config_key(book)?;
        let category_privacy = CategoryPrivacyFlags::for_book(book)?;
        let rebuild_all =
            std::mem::take(&mut state.pending_rebuild_all) || state.external_changes_unwatched;
        let mut dirty_note_ulids = std::mem::take(&mut state.pending_note_ulids);
        // Taken out so any error below leaves the cache empty (rebuilt next call), never stale.
        let reusable = state.cached.take().filter(|cached| {
            !rebuild_all
                && cached.book_root == book.root
                && cached.config_key == config_key
                && cached.category_privacy == category_privacy
        });
        let rebuilt = match reusable {
            None => build_full(book, config_key, category_privacy)?,
            Some(mut cached) => {
                let (changes, next_cursor) =
                    book.store.change_log().changes_since(cached.store_cursor);
                match changes {
                    StoreChangesSince::BookWide => build_full(book, config_key, category_privacy)?,
                    StoreChangesSince::NoteUlids(store_note_ulids) => {
                        dirty_note_ulids.extend(store_note_ulids);
                        if !dirty_note_ulids.is_empty() {
                            let (engine, rereads) = refresh_notes(
                                book,
                                &cached.snapshot.engine,
                                &dirty_note_ulids,
                                &cached.category_privacy,
                            )?;
                            cached.overlap.apply_note_changes(
                                &rereads,
                                engine.semantic_corpus(),
                                &cached.category_privacy,
                                &book.config.overlap,
                            );
                            cached.notebox_badges.apply_note_changes(&rereads);
                            cached.snapshot = Arc::new(CachedSearchEngine::new(engine));
                        }
                        cached.store_cursor = next_cursor;
                        cached
                    }
                }
            }
        };
        state.cached = Some(rebuilt);
        Ok(state)
    }

    pub fn invalidate(&self, scope: CacheScope) {
        match scope {
            CacheScope::Notes(note_ulids) => self.invalidate_notes(note_ulids),
            CacheScope::All => self.invalidate_all(),
        }
    }

    /// Mark notes (by ulid) for rereading on the next [`engine`](Self::engine) call. A string that
    /// is not a ulid cannot name a cached note, so it marks everything instead.
    pub fn invalidate_notes(&self, note_ulids: impl IntoIterator<Item = String>) {
        let mut state = self.lock_state();
        for note_ulid in note_ulids {
            if ulid::Ulid::from_string(&note_ulid).is_ok() {
                state.pending_note_ulids.insert(note_ulid.to_lowercase());
            } else {
                tracing::warn!(note_ulid = %crate::log_redaction::loggable(&note_ulid), "search cache: not a ulid, rebuilding all");
                state.pending_rebuild_all = true;
            }
        }
    }

    /// Also drops the cached corpus and index connection now rather than at the next call, so a
    /// closed book's or a relocked session's plaintext does not linger in memory.
    pub fn invalidate_all(&self) {
        {
            let mut state = self.lock_state();
            state.cached = None;
            state.pending_rebuild_all = true;
            state.pending_note_ulids.clear();
        }
        self.drop_search_index();
    }

    /// While external changes go unwatched (the shell's file watcher failed to start or stopped),
    /// nothing reports edits by other programs, so every call rebuilds instead of trusting the
    /// cache. Cleared once a watcher runs again.
    pub fn set_external_changes_unwatched(&self, unwatched: bool) {
        self.lock_state().external_changes_unwatched = unwatched;
    }

    fn lock_state(&self) -> MutexGuard<'_, SearchCorpusCacheState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The config the engine and overlap state bake in: vector compatibility (embedding), ranking
/// (search) and overlap thresholds (shingle settings shape the cached index).
fn search_cache_config_key(book: &Book) -> CoreResult<String> {
    serde_json::to_string(&(
        &book.config.embedding,
        &book.config.search,
        &book.config.overlap,
    ))
    .map_err(|error| CoreError::Parse {
        context: "search cache config key".into(),
        message: error.to_string(),
    })
}

fn build_full(
    book: &Book,
    config_key: String,
    category_privacy: CategoryPrivacyFlags,
) -> CoreResult<CachedSearchCorpus> {
    // The cursor is taken before reading, so a write racing the read shows up next call.
    let store_cursor = book.store.change_log().cursor();
    // One read serves both the corpus and the book order (which needs the removed notes' priors
    // to bridge over them).
    let all_notes = book.store.read_all_notes()?;
    let overlap = OverlapCacheEntry::from_all_notes(&all_notes, &category_privacy);
    let notebox_badges = NoteboxBadgeIndex::from_all_notes(&all_notes);
    let mut notes: Vec<Note> = all_notes
        .into_iter()
        .filter(|note| category_privacy.note_is_searchable_in(note, NoteVisibility::Active))
        .collect();
    notes.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    let loaded = load_embedding_corpus(book, &notes)?;
    let engine = SearchEngine::build_from_vectors(notes, loaded.vectors, &book.config);
    Ok(CachedSearchCorpus {
        book_root: book.root.clone(),
        store_cursor,
        config_key,
        category_privacy,
        snapshot: Arc::new(CachedSearchEngine::new(engine)),
        overlap,
        notebox_badges,
    })
}

/// A dirty note's ulid and what rereading it found (`None`: gone or unreadable). Includes notes
/// the corpus gate leaves out, which the book order still needs.
pub(super) type NoteReread = (String, Option<Note>);

/// A new engine with the dirty notes reread (or dropped when gone or gated); every other note and
/// its vectors are carried over by pointer, and with them their lexical documents.
fn refresh_notes(
    book: &Book,
    previous: &SearchEngine,
    dirty_note_ulids: &BTreeSet<String>,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<(SearchEngine, Vec<NoteReread>)> {
    let mut entries: Vec<(Arc<Note>, Arc<NoteVectors>)> = previous
        .notes()
        .iter()
        .zip(previous.vectors())
        .filter(|(note, _)| !dirty_note_ulids.contains(note.id.ulid()))
        .map(|(note, vectors)| (Arc::clone(note), Arc::clone(vectors)))
        .collect();
    let cached_ids: HashMap<&str, &NoteId> = previous
        .notes()
        .iter()
        .map(|note| (note.id.ulid(), &note.id))
        .collect();
    // Only needed for a dirty note the cache has not seen (newly created or newly ungated).
    let mut indexed_ids: Option<HashMap<String, NoteId>> = None;
    let mut rereads: Vec<NoteReread> = Vec::with_capacity(dirty_note_ulids.len());
    for note_ulid in dirty_note_ulids {
        let note_id = match cached_ids.get(note_ulid.as_str()) {
            Some(note_id) => (*note_id).clone(),
            None => {
                let indexed = indexed_ids.get_or_insert_with(|| indexed_ids_by_ulid(book));
                match indexed.get(note_ulid) {
                    Some(note_id) => note_id.clone(),
                    None => {
                        rereads.push((note_ulid.clone(), None));
                        continue;
                    }
                }
            }
        };
        let note = read_dirty_note(book, &note_id)?;
        rereads.push((note_ulid.clone(), note.clone()));
        let Some(note) = note else {
            continue;
        };
        if !category_privacy.note_is_searchable_in(&note, NoteVisibility::Active) {
            continue;
        }
        let mut loaded = load_embedding_corpus(book, std::slice::from_ref(&note))?;
        let vectors = loaded.vectors.pop().expect("one vector set per note");
        entries.push((Arc::new(note), Arc::new(vectors)));
    }
    entries.sort_by(|(left, _), (right, _)| left.id.as_str().cmp(right.id.as_str()));
    let (notes, vectors): (Vec<Arc<Note>>, Vec<Arc<NoteVectors>>) = entries.into_iter().unzip();
    Ok((
        SearchEngine::refreshed_from(previous, notes, vectors, &book.config),
        rereads,
    ))
}

fn indexed_ids_by_ulid(book: &Book) -> HashMap<String, NoteId> {
    book.store
        .indexed_note_ids_including_unparseable()
        .into_iter()
        .map(|note_id| (note_id.ulid().to_string(), note_id))
        .collect()
}

/// Reread one dirty note. Matches a full build's `read_all_notes`: an I/O failure fails the call,
/// while a note that does not parse (or whose id is in two files) is left out of the corpus.
fn read_dirty_note(book: &Book, note_id: &NoteId) -> CoreResult<Option<Note>> {
    match book.store.read_note_if_exists(note_id) {
        Ok(note) => Ok(note),
        Err(CoreError::Io(error)) => Err(CoreError::Io(error)),
        Err(error) => {
            tracing::warn!(note = %crate::log_redaction::loggable(note_id), error = %crate::log_redaction::loggable(&error), "search cache: leaving out unreadable note");
            Ok(None)
        }
    }
}

#[cfg(test)]
#[path = "search_cache_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "search_cache_test_support.rs"]
mod test_support;

/// Ulids of the notes in a cached engine, for tests.
#[cfg(test)]
pub(crate) fn cached_note_ulids(
    snapshot: &CachedSearchEngine,
) -> std::collections::HashSet<String> {
    snapshot
        .engine
        .notes()
        .iter()
        .map(|note| note.id.ulid().to_string())
        .collect()
}
