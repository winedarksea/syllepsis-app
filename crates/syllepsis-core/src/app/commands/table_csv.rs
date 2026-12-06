//! A Table note's cell grid, stored as an RFC-4180 CSV companion file beside its `.md` file.

use crate::error::CoreResult;
use crate::id::NoteId;
use crate::storage::{layout, write_atomic, Book};

/// Read the CSV companion file for a Table note. Returns an empty 5×3 grid if absent.
pub fn read_table_data(book: &Book, id: &str) -> CoreResult<Vec<Vec<String>>> {
    let id = NoteId::parse(id)?;
    let path = layout::table_companion_csv_path(&book.root, &id);
    if !path.exists() {
        return Ok(empty_table_grid());
    }
    let text = std::fs::read_to_string(&path)?;
    Ok(decode_csv(&text))
}

/// Write the CSV companion file for a Table note.
pub fn save_table_data(book: &Book, id: &str, rows: Vec<Vec<String>>) -> CoreResult<()> {
    let id = NoteId::parse(id)?;
    let path = layout::table_companion_csv_path(&book.root, &id);
    write_atomic(&path, encode_csv(&rows).as_bytes())?;
    Ok(())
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
