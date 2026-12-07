//! A Table note's cell grid (its companion CSV). Saves are revision-checked: the editor sends the
//! `csv_revision` its grid was loaded or last saved at, and a file changed since is refused with
//! `TableDataCommandError::StaleTableData` instead of overwritten. Mirrored in
//! `frontend/src/lib/tableDataSaveErrors.ts`.

use serde::Serialize;
use tauri::{AppHandle, State};

use syllepsis_core::app::commands::{self as app, TableData, TableDataSaveOutcome};

use crate::book_lock::{lock_book, with_book_on_worker};
use crate::state::AppState;

/// Read the CSV companion file for a Table note and its revision. An absent file reads as an
/// empty 5×3 grid.
#[tauri::command]
pub async fn read_table_data(app_handle: AppHandle, note_id: String) -> Result<TableData, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        app::read_table_data(book, &note_id).map_err(|e| e.to_string())
    })
    .await
}

/// A table save's failure. `StaleTableData` is typed so the editor keeps the draft and offers
/// reload or overwrite; overwriting re-sends with `current_csv_revision`. Nothing was written in
/// either case.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum TableDataCommandError {
    StaleTableData {
        message: String,
        current_csv_revision: String,
    },
    Failed {
        message: String,
    },
}

const STALE_TABLE_DATA_MESSAGE: &str =
    "the table changed on disk since it was loaded; reload it or overwrite it with your version";

/// Write the CSV companion file for a Table note if it is still at `expected_csv_revision`.
/// Returns the revision of the bytes written, for the next save.
#[tauri::command]
pub fn save_table_data(
    state: State<AppState>,
    note_id: String,
    rows: Vec<Vec<String>>,
    expected_csv_revision: String,
) -> Result<String, TableDataCommandError> {
    save_table_data_impl(&state, &note_id, rows, &expected_csv_revision)
}

pub(crate) fn save_table_data_impl(
    state: &AppState,
    note_id: &str,
    rows: Vec<Vec<String>>,
    expected_csv_revision: &str,
) -> Result<String, TableDataCommandError> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| TableDataCommandError::Failed {
            message: "no book is open".to_string(),
        })?;
    match app::save_table_data(book, note_id, rows, expected_csv_revision) {
        Ok(TableDataSaveOutcome::Saved { csv_revision }) => Ok(csv_revision),
        Ok(TableDataSaveOutcome::StaleCsv {
            current_csv_revision,
        }) => Err(TableDataCommandError::StaleTableData {
            message: STALE_TABLE_DATA_MESSAGE.to_string(),
            current_csv_revision,
        }),
        Err(error) => Err(TableDataCommandError::Failed {
            message: error.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::model::ObjectType;
    use syllepsis_core::storage::{layout, Book};
    use syllepsis_core::NoteId;

    #[test]
    fn stale_table_save_is_a_typed_conflict_and_writes_nothing() {
        let directory = tempfile::tempdir().unwrap();
        let book = Book::create(directory.path().join("book"), "Test Book").unwrap();
        let table = app::create_note(&book, ObjectType::Table, "table", None).unwrap();
        let loaded_revision = app::read_table_data(&book, &table.id).unwrap().csv_revision;
        let csv_path =
            layout::table_companion_csv_path(&book.root, &NoteId::parse(&table.id).unwrap());
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);
        std::fs::write(&csv_path, "edited,elsewhere").unwrap();

        let error = save_table_data_impl(
            &state,
            &table.id,
            vec![vec!["stale".to_string()]],
            &loaded_revision,
        )
        .unwrap_err();

        assert_eq!(
            error,
            TableDataCommandError::StaleTableData {
                message: STALE_TABLE_DATA_MESSAGE.to_string(),
                current_csv_revision: app::table_csv_revision_for_bytes(Some(b"edited,elsewhere")),
            }
        );
        assert_eq!(
            std::fs::read_to_string(&csv_path).unwrap(),
            "edited,elsewhere"
        );
        let wire = serde_json::to_value(&error).unwrap();
        assert_eq!(wire["kind"], "stale_table_data");
    }
}
