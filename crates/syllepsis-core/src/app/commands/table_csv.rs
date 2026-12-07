//! A Table note's cell grid, stored as an RFC-4180 CSV companion file beside its `.md` file.

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::CoreResult;
use crate::id::NoteId;
use crate::storage::{layout, write_atomic, Book};

/// The revision of a Table note with no CSV file yet. Not a hex digest, so it never collides with
/// the revision of a real file.
pub const ABSENT_TABLE_CSV_REVISION: &str = "absent";

/// A Table note's cells plus the revision of the CSV bytes they were decoded from. The editor sends
/// the revision back with its save so a grid loaded before another write cannot overwrite it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TableData {
    pub rows: Vec<Vec<String>>,
    pub csv_revision: String,
}

/// How a revision-checked table save ended. `StaleCsv` wrote nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableDataSaveOutcome {
    Saved { csv_revision: String },
    StaleCsv { current_csv_revision: String },
}

/// SHA-256 (hex) of the CSV bytes, or [`ABSENT_TABLE_CSV_REVISION`] when there is no file.
pub fn table_csv_revision_for_bytes(bytes: Option<&[u8]>) -> String {
    match bytes {
        Some(bytes) => Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        None => ABSENT_TABLE_CSV_REVISION.to_string(),
    }
}

/// The companion CSV's bytes, `None` when the file does not exist.
fn read_table_csv_bytes(path: &std::path::Path) -> CoreResult<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Read the CSV companion file for a Table note and its revision. An absent file reads as an
/// empty 5×3 grid at [`ABSENT_TABLE_CSV_REVISION`].
pub fn read_table_data(book: &Book, id: &str) -> CoreResult<TableData> {
    let id = NoteId::parse(id)?;
    let path = layout::table_companion_csv_path(&book.root, &id);
    let Some(bytes) = read_table_csv_bytes(&path)? else {
        return Ok(TableData {
            rows: empty_table_grid(),
            csv_revision: ABSENT_TABLE_CSV_REVISION.to_string(),
        });
    };
    let csv_revision = table_csv_revision_for_bytes(Some(&bytes));
    let text = String::from_utf8(bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    Ok(TableData {
        rows: decode_csv(&text),
        csv_revision,
    })
}

/// Write the CSV companion file for a Table note, but only if it is still at
/// `expected_csv_revision` (the revision the grid was loaded or last saved at). A file changed
/// since (a sync pull, a hand edit) is left untouched and reported as `StaleCsv`: writing would
/// silently drop that change. Callers hold the book lock, which sync's local writes also take;
/// an outside editor writing between the check and the write is not guarded against.
pub fn save_table_data(
    book: &Book,
    id: &str,
    rows: Vec<Vec<String>>,
    expected_csv_revision: &str,
) -> CoreResult<TableDataSaveOutcome> {
    let id = NoteId::parse(id)?;
    let path = layout::table_companion_csv_path(&book.root, &id);
    let current_csv_revision =
        table_csv_revision_for_bytes(read_table_csv_bytes(&path)?.as_deref());
    if current_csv_revision != expected_csv_revision {
        return Ok(TableDataSaveOutcome::StaleCsv {
            current_csv_revision,
        });
    }
    let encoded = encode_csv(&rows);
    write_atomic(&path, encoded.as_bytes())?;
    Ok(TableDataSaveOutcome::Saved {
        csv_revision: table_csv_revision_for_bytes(Some(encoded.as_bytes())),
    })
}

/// The grid a new Table note starts with.
pub(super) fn empty_table_grid() -> Vec<Vec<String>> {
    vec![vec![String::new(); 3]; 5]
}

/// Encode a 2-D string grid as RFC-4180 CSV. A cell holding a line-break character (`\r` or
/// `\n`) is quoted so the decoder keeps it as cell text instead of reading a row break.
pub(super) fn encode_csv(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|row| {
            // A lone empty cell would encode as an empty line, which the decoder reads as the
            // optional trailing line break when it is last; quoting keeps the row.
            if matches!(row.as_slice(), [only] if only.is_empty()) {
                return "\"\"".to_string();
            }
            row.iter()
                .map(|cell| {
                    if cell.contains([',', '"', '\n', '\r']) {
                        format!("\"{}\"", cell.replace('"', "\"\""))
                    } else {
                        cell.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Decode RFC-4180 CSV into a 2-D string grid. Inside quotes every character is cell text,
/// carriage returns included; outside quotes `\n`, `\r\n` and a lone `\r` each end a row.
fn decode_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    // RFC 4180 allows a line break after the last record; it must not read as one more empty row.
    let mut last_char_ended_a_row = false;

    while let Some(ch) = chars.next() {
        last_char_ended_a_row = matches!(ch, '\r' | '\n') && !in_quotes;
        match ch {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    in_quotes = false;
                }
            }
            '"' => in_quotes = true,
            ',' if !in_quotes => {
                row.push(std::mem::take(&mut cell));
            }
            '\r' | '\n' if !in_quotes => {
                if ch == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if last_char_ended_a_row {
        return rows;
    }
    row.push(cell);
    if !row.iter().all(|c| c.is_empty()) || !rows.is_empty() {
        rows.push(row);
    }
    rows
}
