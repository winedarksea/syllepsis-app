//! Persistent `_derived/search.sqlite` index: the FTS5 rows behind the keyword lane.
//!
//! The in-memory [`SearchEngine`](super::SearchEngine) remains the source of ranking semantics.
//! Only the keyword lane reads SQLite (FTS5's BM25); the exact lane, the vector lane and the
//! facet counts run on the engine's own notes and vectors, which already hold the same data, so
//! no vector or category ever needs to be written to (or read back from) disk.

use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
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

    /// Rewrite the index from `engine` unless it already holds the same content, judged by
    /// hashing every document and vector.
    pub fn rebuild_from_engine(&mut self, engine: &SearchEngine) -> CoreResult<()> {
        let snapshot_key = engine_snapshot_hash(engine);
        self.rebuild_unless_snapshot_key_matches(engine, &snapshot_key)
    }

    /// Rewrite the index from a cached engine unless it was last written from the same cache
    /// `generation`, skipping the whole-corpus hash. Generations are never reused (see
    /// `app::search_cache`), and the `gen:` prefix keeps them apart from content hashes.
    pub fn rebuild_from_engine_for_generation(
        &mut self,
        engine: &SearchEngine,
        generation: &str,
    ) -> CoreResult<()> {
        self.rebuild_unless_snapshot_key_matches(engine, &format!("gen:{generation}"))
    }

    fn rebuild_unless_snapshot_key_matches(
        &mut self,
        engine: &SearchEngine,
        snapshot_key: &str,
    ) -> CoreResult<()> {
        let existing_key = self
            .conn
            .query_row(
                "SELECT value FROM search_meta WHERE key = 'snapshot_hash'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok();
        if existing_key.as_deref() == Some(snapshot_key) {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "
            DELETE FROM notes;
            DELETE FROM note_fts;
            ",
        )?;

        for (idx, note) in engine.notes().iter().enumerate() {
            tx.execute(
                "INSERT INTO notes(note_index, note_id, title, summary, snippet_source, document)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    idx as i64,
                    note.id.to_string(),
                    note.title,
                    note.summary,
                    note.body,
                    engine.documents()[idx],
                ],
            )?;
            tx.execute(
                "INSERT INTO note_fts(rowid, title, summary, document) VALUES (?1, ?2, ?3, ?4)",
                params![
                    idx as i64 + 1,
                    note.title,
                    note.summary,
                    engine.documents()[idx],
                ],
            )?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO search_meta(key, value) VALUES ('snapshot_hash', ?1)",
            params![snapshot_key],
        )?;
        tx.commit()?;
        Ok(())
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
        let documents_lower = time_stage(&mut timings.lexical_build, || engine.documents_lower());
        let exact = time_stage(&mut timings.exact_lane, || {
            ids_only(match_exact_lowered(documents_lower, query))
        });
        let fts = time_stage(&mut timings.fts_lane, || self.fts_ranked_indices(query))?;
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
                    engine.search_hit_for_index(idx, score, query, signals)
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

    fn fts_ranked_indices(&self, query: &str) -> CoreResult<Vec<usize>> {
        let fts_query = fts_query(query);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT rowid - 1 AS note_index
             FROM note_fts
             WHERE note_fts MATCH ?1
             ORDER BY bm25(note_fts)",
        )?;
        let rows = stmt.query_map(params![fts_query], |row| row.get::<_, i64>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row? as usize);
        }
        Ok(out)
    }
}

/// Hashes exactly what the index stores per note: its id and document text.
fn engine_snapshot_hash(engine: &SearchEngine) -> String {
    let mut hasher = Sha256::new();
    for (index, note) in engine.notes().iter().enumerate() {
        hasher.update(note.id.as_str().as_bytes());
        hasher.update(engine.documents()[index].as_bytes());
    }
    format!("{:x}", hasher.finalize())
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

impl From<rusqlite::Error> for CoreError {
    fn from(error: rusqlite::Error) -> Self {
        CoreError::Model(format!("sqlite search index: {error}"))
    }
}

#[cfg(test)]
#[path = "sqlite_index_tests.rs"]
mod tests;
