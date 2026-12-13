//! Persistent `_derived/search.sqlite` index: the FTS5 rows behind the keyword lane.
//!
//! The in-memory [`SearchEngine`](super::SearchEngine) remains the source of ranking semantics.
//! Only the keyword lane reads SQLite (FTS5's BM25); the exact lane, the vector lane and the
//! facet counts run on the engine's own notes and vectors, which already hold the same data, so
//! no vector or category ever needs to be written to (or read back from) disk.

use rusqlite::{params, Connection};
use std::path::Path;

use crate::embeddings::Embedding;
use crate::error::{CoreError, CoreResult};
use crate::search::exact::match_exact_lowered;
use crate::search::filter::SearchFilter;
use crate::search::hybrid_fusion::fuse_hybrid_lanes;
use crate::search::results::{SearchHit, SearchResults};
use crate::search::search_stage_timings::{time_stage, SearchStageTimings};
use crate::search::SearchEngine;

pub(crate) const SQLITE_SEARCH_DB: &str = "search.sqlite";
/// How long a write waits for another connection's write (the search cache's held connection vs
/// a purge's own) before failing: a purge that fails leaves note text on disk until next search.
const SQLITE_BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
pub struct SqliteSearchIndex {
    conn: Connection,
}

impl SqliteSearchIndex {
    pub fn open(derived_dir: &Path) -> CoreResult<SqliteSearchIndex> {
        std::fs::create_dir_all(derived_dir)?;
        let conn = Connection::open(derived_dir.join(SQLITE_SEARCH_DB))?;
        conn.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
        let index = SqliteSearchIndex { conn };
        index.enable_secure_delete()?;
        index.ensure_schema()?;
        Ok(index)
    }

    /// Open only if the index file already exists, so privacy purges never create one.
    pub fn open_existing(derived_dir: &Path) -> CoreResult<Option<SqliteSearchIndex>> {
        if !derived_dir.join(SQLITE_SEARCH_DB).exists() {
            return Ok(None);
        }
        SqliteSearchIndex::open(derived_dir).map(Some)
    }

    pub fn search(
        &self,
        engine: &SearchEngine,
        query: &str,
        filter: &SearchFilter,
        query_embedding: Option<&Embedding>,
    ) -> CoreResult<SearchResults> {
        self.search_timed(
            engine,
            query,
            filter,
            query_embedding,
            &mut SearchStageTimings::default(),
        )
    }

    /// [`search`](Self::search), adding each lane's time to `timings`.
    pub fn search_timed(
        &self,
        engine: &SearchEngine,
        query: &str,
        filter: &SearchFilter,
        query_embedding: Option<&Embedding>,
        timings: &mut SearchStageTimings,
    ) -> CoreResult<SearchResults> {
        let documents = time_stage(&mut timings.lexical_build, || engine.lexical_documents());
        let exact = time_stage(&mut timings.exact_lane, || {
            ids_only(match_exact_lowered(
                documents.iter().map(|document| document.text_lower()),
                query,
            ))
        });
        let fts = time_stage(&mut timings.fts_lane, || {
            self.fts_ranked_indices(engine, query)
        })?;
        // The engine holds the same fresh vectors the index used to store, and ranks them the
        // same way (best part per note, positive cosines only, stable in note order).
        let vector_scored = time_stage(&mut timings.vector_lane, || match query_embedding {
            Some(emb) => engine.vector_ranking_embedding(emb),
            None => Vec::new(),
        });
        let (mut fused, lane_ranks) =
            fuse_hybrid_lanes(exact, fts, vector_scored, engine.search_config());

        // Tiebreaker: among equal RRF scores, longer-body notes rank first (penalizes title-only
        // notes — body length 0 — without touching the zero-centroid path).
        fused.sort_by(|(a_idx, a_score), (b_idx, b_score)| {
            b_score.total_cmp(a_score).then_with(|| {
                engine.notes()[*b_idx]
                    .body
                    .len()
                    .cmp(&engine.notes()[*a_idx].body.len())
            })
        });

        let facets = time_stage(&mut timings.facet_counts, || {
            engine.facet_counts_for_indices(fused.iter().map(|(idx, _)| *idx))
        });
        let hits: Vec<SearchHit> = time_stage(&mut timings.hit_shaping, || {
            fused
                .into_iter()
                .filter(|(idx, _)| engine.passes_filter(*idx, filter))
                .take(engine.search_config().result_limit)
                .map(|(idx, score)| {
                    let signals = lane_ranks.signals_for(idx, score);
                    engine.search_hit_for_index(idx, score, query, query_embedding, signals)
                })
                .collect()
        });
        Ok(SearchResults { hits, facets })
    }

    pub fn persisted_note_count(&self) -> CoreResult<usize> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM notes", [], |row| row.get(0))?;
        Ok(count as usize)
    }

    /// Engine indices of the notes FTS5 matches, best BM25 first. Ties go to the lower engine
    /// index (note id order), which is the order the rows had when rowids were engine indices.
    fn fts_ranked_indices(&self, engine: &SearchEngine, query: &str) -> CoreResult<Vec<usize>> {
        let fts_query = fts_query(query);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT notes.note_id, bm25(note_fts)
             FROM note_fts JOIN notes ON notes.fts_rowid = note_fts.rowid
             WHERE note_fts MATCH ?1",
        )?;
        let rows = stmt.query_map(params![fts_query], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?;
        let corpus = engine.semantic_corpus();
        let mut ranked: Vec<(usize, f64)> = Vec::new();
        for row in rows {
            let (note_id, bm25_score) = row?;
            // Every search syncs the index from this engine first, so a row that maps to no note
            // means the two diverged: fail rather than silently drop a match.
            let index = corpus.index_of(&note_id).ok_or_else(|| {
                CoreError::Model("search index row has no note in the search corpus".into())
            })?;
            ranked.push((index, bm25_score));
        }
        // FTS5's bm25() is lower-is-better.
        ranked.sort_by(|(left_index, left_score), (right_index, right_score)| {
            left_score
                .total_cmp(right_score)
                .then(left_index.cmp(right_index))
        });
        Ok(ranked.into_iter().map(|(index, _)| index).collect())
    }
}

fn ids_only(ranked: Vec<(usize, f32)>) -> Vec<usize> {
    ranked.into_iter().map(|(idx, _)| idx).collect()
}

/// Same stopword filtering as the in-memory BM25 lane, so both keyword paths agree.
fn fts_query(query: &str) -> String {
    super::stopwords::without_search_stopwords(crate::text::tokenize(query)).join(" OR ")
}

#[path = "sqlite_index_purge.rs"]
mod purge;

#[path = "sqlite_index_schema.rs"]
mod schema;

#[path = "sqlite_index_sync.rs"]
mod sync;

pub use sync::IndexSyncChanges;
#[cfg(test)]
pub(crate) use sync::SYNCED_GENERATION_KEY;

impl From<rusqlite::Error> for CoreError {
    fn from(error: rusqlite::Error) -> Self {
        CoreError::Model(format!("sqlite search index: {error}"))
    }
}

#[cfg(test)]
#[path = "sqlite_index_tests.rs"]
mod tests;
