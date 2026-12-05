//! Targeted row removal for notes that must leave the index (locked, excluded, or purged) without
//! waiting for the next full rebuild. Relies on the `secure_delete` settings applied at open.

use rusqlite::{params, OptionalExtension, Transaction};

use super::SqliteSearchIndex;
use crate::error::CoreResult;

impl SqliteSearchIndex {
    /// Remove every row derived from `note_id`. Returns whether the note was indexed.
    pub fn delete_note_rows(&mut self, note_id: &str) -> CoreResult<bool> {
        let tx = self.conn.transaction()?;
        let removed = delete_rows_for(&tx, note_id)?;
        if removed {
            invalidate_snapshot(&tx)?;
        }
        tx.commit()?;
        Ok(removed)
    }

    /// Remove the rows of every indexed note for which `keep` returns false. Returns how many
    /// notes were removed.
    pub fn retain_note_rows(&mut self, keep: impl Fn(&str) -> bool) -> CoreResult<usize> {
        let tx = self.conn.transaction()?;
        let indexed_note_ids: Vec<String> = {
            let mut stmt = tx.prepare("SELECT note_id FROM notes")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<_, _>>()?
        };
        let mut removed = 0;
        for note_id in indexed_note_ids.iter().filter(|id| !keep(id)) {
            if delete_rows_for(&tx, note_id)? {
                removed += 1;
            }
        }
        if removed > 0 {
            invalidate_snapshot(&tx)?;
        }
        tx.commit()?;
        Ok(removed)
    }
}

fn delete_rows_for(tx: &Transaction<'_>, note_id: &str) -> CoreResult<bool> {
    let note_index: Option<i64> = tx
        .query_row(
            "SELECT note_index FROM notes WHERE note_id = ?1",
            params![note_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(note_index) = note_index else {
        return Ok(false);
    };
    tx.execute(
        "DELETE FROM note_vectors WHERE note_index = ?1",
        params![note_index],
    )?;
    tx.execute(
        "DELETE FROM note_categories WHERE note_index = ?1",
        params![note_index],
    )?;
    tx.execute(
        "DELETE FROM notes WHERE note_index = ?1",
        params![note_index],
    )?;
    // FTS rows are keyed by note_index + 1 (see `rebuild_from_engine`).
    tx.execute(
        "DELETE FROM note_fts WHERE rowid = ?1",
        params![note_index + 1],
    )?;
    Ok(true)
}

/// The remaining rows no longer match any engine snapshot, so the next search must rebuild.
fn invalidate_snapshot(tx: &Transaction<'_>) -> CoreResult<()> {
    tx.execute("DELETE FROM search_meta WHERE key = 'snapshot_hash'", [])?;
    Ok(())
}
