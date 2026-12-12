//! Schema creation/migration and the secure-delete settings for `_derived/search.sqlite`.

use rusqlite::params;

use super::SqliteSearchIndex;
use crate::error::CoreResult;

// v4: vectors and categories no longer stored (ranked from memory); bumping drops a v3 file's
// tables, so its plaintext-derived vector blobs leave the disk (secure_delete zeroes the pages).
const SCHEMA_VERSION: i64 = 4;

impl SqliteSearchIndex {
    /// The index holds note plaintext, so deleted rows must not survive in free pages: SQLite's
    /// `secure_delete` zeroes freed b-tree content and the journal, and FTS5's `secure-delete`
    /// removes a row's tokens from the inverted index immediately instead of leaving them in old
    /// segments until the next merge.
    pub(super) fn enable_secure_delete(&self) -> CoreResult<()> {
        self.conn.pragma_update(None, "secure_delete", "ON")?;
        Ok(())
    }

    pub(super) fn ensure_schema(&self) -> CoreResult<()> {
        let existing_version = self
            .conn
            .query_row(
                "SELECT value FROM search_meta WHERE key = 'schema_version'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|value| value.parse::<i64>().ok());
        // The version row is written last, in the same transaction as the tables and the FTS5
        // secure-delete option (both persistent), so a matching version means all are in place:
        // an open then costs one read instead of several write transactions.
        if existing_version == Some(SCHEMA_VERSION) {
            return Ok(());
        }
        // Dropping the transaction on an error rolls everything back.
        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch(
            "
            DROP TABLE IF EXISTS note_vectors;
            DROP TABLE IF EXISTS note_categories;
            DROP TABLE IF EXISTS notes;
            DROP TABLE IF EXISTS note_fts;
            DROP TABLE IF EXISTS search_meta;
            CREATE TABLE search_meta(
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE notes(
                note_index INTEGER PRIMARY KEY,
                note_id TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                summary TEXT NOT NULL,
                snippet_source TEXT NOT NULL,
                document TEXT NOT NULL
            );
            CREATE VIRTUAL TABLE note_fts
                USING fts5(title, summary, document, tokenize = 'unicode61');
            INSERT INTO note_fts(note_fts, rank) VALUES('secure-delete', 1);
            ",
        )?;
        tx.execute(
            "INSERT INTO search_meta(key, value) VALUES ('schema_version', ?1)",
            params![SCHEMA_VERSION.to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }
}
