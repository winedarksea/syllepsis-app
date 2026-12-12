//! Bringing `_derived/search.sqlite` in line with an engine by diff: a note's rows are rewritten
//! only when it is new, gone, or its content hash changed. Every engine (the cached `Active` one,
//! an Archive/Trash one, the first one after a restart) goes through the same diff, so a single
//! edit or an app restart no longer rewrites (and secure-deletes) every row.

use std::collections::HashMap;

use rusqlite::{params, OptionalExtension, Transaction};

use super::SqliteSearchIndex;
use crate::error::CoreResult;
use crate::search::SearchEngine;

/// `search_meta` key naming the cache generation whose engine the rows were last synced from.
pub(crate) const SYNCED_GENERATION_KEY: &str = "synced_generation";

/// What one sync changed, for tests and timing logs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IndexSyncChanges {
    pub rows_deleted: usize,
    pub rows_inserted: usize,
}

impl SqliteSearchIndex {
    /// Sync from an uncached engine (Archive/Trash searches).
    pub fn sync_from_engine(&mut self, engine: &SearchEngine) -> CoreResult<IndexSyncChanges> {
        let tx = self.conn.transaction()?;
        let changes = apply_diff(&tx, engine)?;
        // The rows now describe this engine, not whichever generation was recorded; with no
        // change they still describe that generation exactly, so its record stays.
        if changes != IndexSyncChanges::default() {
            tx.execute(
                "DELETE FROM search_meta WHERE key = ?1",
                params![SYNCED_GENERATION_KEY],
            )?;
        }
        tx.commit()?;
        Ok(changes)
    }

    /// Sync from the cache's engine, skipping the diff when the rows already came from this
    /// `generation`. Generations are never reused (see `app::search_cache`).
    pub fn sync_from_cached_engine(
        &mut self,
        engine: &SearchEngine,
        generation: &str,
    ) -> CoreResult<IndexSyncChanges> {
        if stored_generation(&self.conn)?.as_deref() == Some(generation) {
            return Ok(IndexSyncChanges::default());
        }
        let tx = self.conn.transaction()?;
        let changes = apply_diff(&tx, engine)?;
        tx.execute(
            "INSERT OR REPLACE INTO search_meta(key, value) VALUES (?1, ?2)",
            params![SYNCED_GENERATION_KEY, generation],
        )?;
        tx.commit()?;
        Ok(changes)
    }
}

fn stored_generation(conn: &rusqlite::Connection) -> CoreResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM search_meta WHERE key = ?1",
            params![SYNCED_GENERATION_KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()?)
}

struct StoredRow {
    fts_rowid: i64,
    content_hash: Vec<u8>,
}

/// Delete the rows of notes that left the engine or changed (secure-delete zeroes them), then
/// insert the engine's new and changed notes.
fn apply_diff(tx: &Transaction<'_>, engine: &SearchEngine) -> CoreResult<IndexSyncChanges> {
    let documents = engine.lexical_documents();
    let stored_rows_by_note_id: HashMap<String, StoredRow> = {
        let mut stmt = tx.prepare("SELECT fts_rowid, note_id, content_hash FROM notes")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(1)?,
                StoredRow {
                    fts_rowid: row.get(0)?,
                    content_hash: row.get(2)?,
                },
            ))
        })?;
        rows.collect::<Result<_, _>>()?
    };
    let unchanged_in_engine = |note_id: &str, stored_row: &StoredRow| {
        engine
            .semantic_corpus()
            .index_of(note_id)
            .is_some_and(|index| documents[index].content_hash()[..] == stored_row.content_hash[..])
    };

    let mut changes = IndexSyncChanges::default();
    let mut delete_note = tx.prepare("DELETE FROM notes WHERE fts_rowid = ?1")?;
    let mut delete_fts = tx.prepare("DELETE FROM note_fts WHERE rowid = ?1")?;
    let mut outdated_fts_rowids: Vec<i64> = stored_rows_by_note_id
        .iter()
        .filter(|(note_id, stored_row)| !unchanged_in_engine(note_id, stored_row))
        .map(|(_, stored_row)| stored_row.fts_rowid)
        .collect();
    // In rowid order: each FTS5 secure delete rewrites the doclist pages holding the row's
    // tokens, and neighbouring rowids share those pages, so ordered deletes stay in the page
    // cache where scattered ones would reload pages for every row.
    outdated_fts_rowids.sort_unstable();
    for fts_rowid in outdated_fts_rowids {
        delete_note.execute(params![fts_rowid])?;
        delete_fts.execute(params![fts_rowid])?;
        changes.rows_deleted += 1;
    }

    let mut insert_note = tx.prepare("INSERT INTO notes(note_id, content_hash) VALUES (?1, ?2)")?;
    let mut insert_fts = tx
        .prepare("INSERT INTO note_fts(rowid, title, summary, document) VALUES (?1, ?2, ?3, ?4)")?;
    for (note, document) in engine.notes().iter().zip(documents) {
        let note_id = note.id.as_str();
        if stored_rows_by_note_id
            .get(note_id)
            .is_some_and(|stored_row| unchanged_in_engine(note_id, stored_row))
        {
            continue;
        }
        insert_note.execute(params![note_id, &document.content_hash()[..]])?;
        let fts_rowid = tx.last_insert_rowid();
        insert_fts.execute(params![
            fts_rowid,
            note.title,
            note.summary,
            document.text()
        ])?;
        changes.rows_inserted += 1;
    }
    Ok(changes)
}
