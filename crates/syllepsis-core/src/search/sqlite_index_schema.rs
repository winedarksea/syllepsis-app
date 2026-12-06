//! Schema creation/migration and the secure-delete settings for `_derived/search.sqlite`.

use rusqlite::params;

use super::SqliteSearchIndex;
use crate::error::CoreResult;

// v3: FTS5 secure-delete + stale vectors withheld; bumping drops any v2 file's tables.
const SCHEMA_VERSION: i64 = 3;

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
        if existing_version != Some(SCHEMA_VERSION) {
            self.conn.execute_batch(
                "
                DROP TABLE IF EXISTS note_vectors;
                DROP TABLE IF EXISTS note_categories;
                DROP TABLE IF EXISTS notes;
                DROP TABLE IF EXISTS note_fts;
                DROP TABLE IF EXISTS search_meta;
                ",
            )?;
        }
        self.conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS search_meta(
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS notes(
                note_index INTEGER PRIMARY KEY,
                note_id TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                summary TEXT NOT NULL,
                snippet_source TEXT NOT NULL,
                document TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS note_categories(
                note_index INTEGER NOT NULL REFERENCES notes(note_index) ON DELETE CASCADE,
                category TEXT NOT NULL,
                PRIMARY KEY(note_index, category)
            );
            CREATE TABLE IF NOT EXISTS note_vectors(
                note_index INTEGER NOT NULL REFERENCES notes(note_index) ON DELETE CASCADE,
                part_index INTEGER NOT NULL,
                dim INTEGER NOT NULL,
                vector_blob BLOB NOT NULL,
                PRIMARY KEY(note_index, part_index)
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS note_fts
                USING fts5(title, summary, document, tokenize = 'unicode61');
            INSERT INTO note_fts(note_fts, rank) VALUES('secure-delete', 1);
            ",
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO search_meta(key, value) VALUES ('schema_version', ?1)",
            params![SCHEMA_VERSION.to_string()],
        )?;
        self.conn.execute(
            "INSERT OR REPLACE INTO search_meta(key, value) VALUES ('vector_backend', 'sqlite-blob-f32')",
            [],
        )?;
        Ok(())
    }
}
