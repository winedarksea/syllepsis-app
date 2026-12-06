//! Persistent `_derived/search.sqlite` index: FTS5 rows plus stored note/chunk vectors.
//!
//! The in-memory [`SearchEngine`](super::SearchEngine) remains the source of ranking semantics.
//! This layer persists its snapshot into SQLite so Phase 2 has a real derived index on disk; queries
//! read exact/FTS/vector candidates back from that index, then reuse the same RRF/result shaping.

use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;

use crate::embeddings::{Embedding, NoteVectors};
use crate::error::{CoreError, CoreResult};
use crate::search::exact::match_exact_lowered;
use crate::search::filter::SearchFilter;
use crate::search::results::{FacetCount, SearchHit, SearchRankingSignals, SearchResults};
use crate::search::rrf::reciprocal_rank_fusion;
use crate::search::SearchEngine;

pub(crate) const SQLITE_SEARCH_DB: &str = "search.sqlite";
pub struct SqliteSearchIndex {
    conn: Connection,
}

impl SqliteSearchIndex {
    pub fn open(derived_dir: &Path) -> CoreResult<SqliteSearchIndex> {
        std::fs::create_dir_all(derived_dir)?;
        let conn = Connection::open(derived_dir.join(SQLITE_SEARCH_DB))?;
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
            DELETE FROM note_vectors;
            DELETE FROM note_categories;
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
            for category in &note.categories {
                tx.execute(
                    "INSERT INTO note_categories(note_index, category) VALUES (?1, ?2)",
                    params![idx as i64, category],
                )?;
            }
            for (part_idx, vector) in rankable_parts(&engine.vectors()[idx]).iter().enumerate() {
                tx.execute(
                    "INSERT INTO note_vectors(note_index, part_index, dim, vector_blob)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        idx as i64,
                        part_idx as i64,
                        vector.len() as i64,
                        embedding_to_blob(vector),
                    ],
                )?;
            }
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
        let exact = ids_only(match_exact_lowered(engine.documents_lower(), query));
        let fts = self.fts_ranked_indices(query)?;
        let vector_scored = match query_embedding {
            Some(emb) => self.vector_ranked_indices(emb)?,
            None => Vec::new(),
        };
        let vector: Vec<usize> = vector_scored.iter().map(|(i, _)| *i).collect();
        let vector_cosines: HashMap<usize, f32> = vector_scored.into_iter().collect();

        let exact_ranks = rank_map(&exact);
        let fts_ranks = rank_map(&fts);
        let vector_ranks = rank_map(&vector);

        let mut fused = reciprocal_rank_fusion(&[exact, fts, vector], engine.search_config());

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

        let facets = self.facet_counts(fused.iter().map(|(idx, _)| *idx))?;
        let hits: Vec<SearchHit> = fused
            .into_iter()
            .filter(|(idx, _)| engine.passes_filter(*idx, filter))
            .take(engine.search_config().result_limit)
            .map(|(idx, score)| {
                let signals = ranking_signals(
                    idx,
                    score,
                    &exact_ranks,
                    &fts_ranks,
                    &vector_ranks,
                    engine.search_config().rrf_k,
                    &vector_cosines,
                );
                engine.search_hit_for_index(idx, score, query, signals)
            })
            .collect();
        Ok(SearchResults { hits, facets })
    }

    pub fn persisted_note_count(&self) -> CoreResult<usize> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM notes", [], |row| row.get(0))?;
        Ok(count as usize)
    }

    pub fn vector_backend(&self) -> CoreResult<String> {
        self.conn
            .query_row(
                "SELECT value FROM search_meta WHERE key = 'vector_backend'",
                [],
                |row| row.get(0),
            )
            .map_err(Into::into)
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

    /// Returns `(note_index, best_cosine_similarity)` pairs, sorted descending by cosine.
    /// The cosine scores are threaded through to `SearchRankingSignals::vector_similarity`.
    fn vector_ranked_indices(&self, query: &Embedding) -> CoreResult<Vec<(usize, f32)>> {
        if query.magnitude() <= f32::EPSILON {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .conn
            .prepare("SELECT note_index, vector_blob FROM note_vectors ORDER BY note_index")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)? as usize, row.get::<_, Vec<u8>>(1)?))
        })?;
        let mut best_by_note: Vec<(usize, f32)> = Vec::new();
        for row in rows {
            let (note_index, vector_blob) = row?;
            let score = embedding_from_blob(&vector_blob)?.cosine_similarity(query);
            if score <= 0.0 {
                continue;
            }
            // Rows arrive ordered by note_index, so one note's parts are adjacent: comparing
            // with the last entry keeps the merge linear.
            match best_by_note.last_mut() {
                Some((last_index, best)) if *last_index == note_index => {
                    if score > *best {
                        *best = score;
                    }
                }
                _ => best_by_note.push((note_index, score)),
            }
        }
        best_by_note.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(best_by_note)
    }

    fn facet_counts(&self, indices: impl Iterator<Item = usize>) -> CoreResult<Vec<FacetCount>> {
        let mut counts = std::collections::BTreeMap::<String, usize>::new();
        let mut stmt = self
            .conn
            .prepare("SELECT category FROM note_categories WHERE note_index = ?1")?;
        for idx in indices {
            let rows = stmt.query_map(params![idx as i64], |row| row.get::<_, String>(0))?;
            for row in rows {
                *counts.entry(row?).or_insert(0) += 1;
            }
        }
        let mut facets: Vec<FacetCount> = counts
            .into_iter()
            .map(|(category, count)| FacetCount { category, count })
            .collect();
        facets.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.category.cmp(&b.category))
        });
        Ok(facets)
    }
}

fn engine_snapshot_hash(engine: &SearchEngine) -> String {
    let mut hasher = Sha256::new();
    for (index, note) in engine.notes().iter().enumerate() {
        hasher.update(note.id.as_str().as_bytes());
        hasher.update(engine.documents()[index].as_bytes());
        for category in &note.categories {
            hasher.update((category.len() as u64).to_le_bytes());
            hasher.update(category.as_bytes());
        }
        for vector in rankable_parts(&engine.vectors()[index]) {
            hasher.update((vector.len() as u64).to_le_bytes());
            for value in &vector.0 {
                hasher.update(value.to_le_bytes());
            }
        }
    }
    format!("{:x}", hasher.finalize())
}

/// Only a note with a fresh centroid ranks by vector; `parts` already holds only fresh vectors,
/// so a note awaiting embedding is withheld from the persisted ranking until re-embedded.
fn rankable_parts(vectors: &NoteVectors) -> &[Embedding] {
    if vectors.has_semantic_signal() {
        &vectors.parts
    } else {
        &[]
    }
}

fn embedding_to_blob(embedding: &Embedding) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(embedding.len() * 4);
    for value in &embedding.0 {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn embedding_from_blob(bytes: &[u8]) -> CoreResult<Embedding> {
    if !bytes.len().is_multiple_of(4) {
        return Err(CoreError::parse(
            "SQLite embedding",
            "BLOB length is not divisible by four",
        ));
    }
    Ok(Embedding::new(
        bytes
            .chunks_exact(4)
            .map(|chunk| f32::from_le_bytes(chunk.try_into().expect("four-byte chunk")))
            .collect(),
    ))
}

fn ids_only(ranked: Vec<(usize, f32)>) -> Vec<usize> {
    ranked.into_iter().map(|(idx, _)| idx).collect()
}

fn rank_map(indices: &[usize]) -> HashMap<usize, usize> {
    indices
        .iter()
        .enumerate()
        .map(|(rank, idx)| (*idx, rank))
        .collect()
}

fn ranking_signals(
    note_index: usize,
    total: f32,
    exact_ranks: &HashMap<usize, usize>,
    bm25_ranks: &HashMap<usize, usize>,
    vector_ranks: &HashMap<usize, usize>,
    rrf_k: f32,
    vector_cosines: &HashMap<usize, f32>,
) -> SearchRankingSignals {
    let exact = exact_ranks
        .get(&note_index)
        .map(|rank| 1.0 / (rrf_k + *rank as f32 + 1.0))
        .unwrap_or(0.0);
    let bm25 = bm25_ranks
        .get(&note_index)
        .map(|rank| 1.0 / (rrf_k + *rank as f32 + 1.0))
        .unwrap_or(0.0);
    let vector = vector_ranks
        .get(&note_index)
        .map(|rank| 1.0 / (rrf_k + *rank as f32 + 1.0))
        .unwrap_or(0.0);
    let vector_similarity = vector_cosines.get(&note_index).copied().unwrap_or(0.0);
    SearchRankingSignals {
        exact,
        bm25,
        vector,
        total,
        vector_similarity,
    }
}

fn fts_query(query: &str) -> String {
    crate::text::tokenize(query).join(" OR ")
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
