//! Reads `_derived/search.sqlite`, with any rollback journal or WAL beside it (both hold page
//! images), as raw bytes, so privacy tests prove a note's text left the file and not only the
//! query results.

use std::path::Path;

use crate::search::sqlite_index::SQLITE_SEARCH_DB;

pub(crate) fn search_index_file_bytes(derived_dir: &Path) -> Vec<u8> {
    let mut bytes = std::fs::read(derived_dir.join(SQLITE_SEARCH_DB)).unwrap();
    for suffix in ["-journal", "-wal"] {
        if let Ok(extra) = std::fs::read(derived_dir.join(format!("{SQLITE_SEARCH_DB}{suffix}"))) {
            bytes.extend(extra);
        }
    }
    bytes
}

pub(crate) fn bytes_contain(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

pub(crate) fn search_index_file_contains(derived_dir: &Path, needle: &str) -> bool {
    bytes_contain(&search_index_file_bytes(derived_dir), needle)
}
