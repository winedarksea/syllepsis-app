//! Table companion CSV round-trips.

use super::*;

fn table_note(book: &Book) -> NoteDto {
    create_note(book, ObjectType::Table, "table", None).unwrap()
}

/// Saves at the file's current revision, as an editor that just loaded it would.
fn save_rows_at_current_revision(book: &Book, id: &str, rows: Vec<Vec<String>>) {
    let current_csv_revision = read_table_data(book, id).unwrap().csv_revision;
    let outcome = save_table_data(book, id, rows, &current_csv_revision).unwrap();
    assert!(
        matches!(outcome, TableDataSaveOutcome::Saved { .. }),
        "{outcome:?}"
    );
}

fn table_csv_path(book: &Book, id: &str) -> std::path::PathBuf {
    layout::table_companion_csv_path(&book.root, &NoteId::parse(id).unwrap())
}

#[test]
fn table_save_at_a_stale_revision_is_refused_and_leaves_the_file_untouched() {
    let (_dir, book) = book();
    let table = table_note(&book);
    save_rows_at_current_revision(&book, &table.id, vec![vec!["loaded".to_string()]]);
    let loaded_revision = read_table_data(&book, &table.id).unwrap().csv_revision;
    // Another writer (a sync pull, a hand edit) changes the file after the grid loaded.
    let csv_path = table_csv_path(&book, &table.id);
    std::fs::write(&csv_path, "changed elsewhere").unwrap();

    let outcome = save_table_data(
        &book,
        &table.id,
        vec![vec!["stale grid".to_string()]],
        &loaded_revision,
    )
    .unwrap();

    assert_eq!(
        outcome,
        TableDataSaveOutcome::StaleCsv {
            current_csv_revision: table_csv_revision_for_bytes(Some(b"changed elsewhere")),
        }
    );
    assert_eq!(
        std::fs::read_to_string(&csv_path).unwrap(),
        "changed elsewhere"
    );
}

#[test]
fn table_save_returns_the_revision_a_later_save_must_send() {
    let (_dir, book) = book();
    let table = table_note(&book);
    std::fs::remove_file(table_csv_path(&book, &table.id)).unwrap();
    assert_eq!(
        read_table_data(&book, &table.id).unwrap().csv_revision,
        ABSENT_TABLE_CSV_REVISION
    );
    let first = save_table_data(
        &book,
        &table.id,
        vec![vec!["one".to_string()]],
        ABSENT_TABLE_CSV_REVISION,
    )
    .unwrap();
    let TableDataSaveOutcome::Saved { csv_revision } = first else {
        panic!("a table without a CSV saves at the absent revision, got {first:?}");
    };
    assert_eq!(
        read_table_data(&book, &table.id).unwrap().csv_revision,
        csv_revision
    );

    let second = save_table_data(
        &book,
        &table.id,
        vec![vec!["two".to_string()]],
        &csv_revision,
    )
    .unwrap();

    assert!(
        matches!(second, TableDataSaveOutcome::Saved { .. }),
        "{second:?}"
    );
    assert_eq!(
        read_table_data(&book, &table.id).unwrap().rows,
        vec![vec!["two".to_string()]]
    );
}

#[test]
fn table_cells_keep_carriage_returns_through_a_save_and_read() {
    let (_dir, book) = book();
    let table = table_note(&book);
    let rows = vec![
        vec!["windows\r\nline".to_string(), "lone\rreturn".to_string()],
        vec!["plain".to_string(), "comma, \"quote\"\nnewline".to_string()],
    ];

    save_rows_at_current_revision(&book, &table.id, rows.clone());

    assert_eq!(read_table_data(&book, &table.id).unwrap().rows, rows);
}

#[test]
fn table_csv_written_with_crlf_line_endings_reads_as_separate_rows() {
    let (_dir, book) = book();
    let table = table_note(&book);
    let table_id = NoteId::parse(&table.id).unwrap();
    let csv_path = layout::table_companion_csv_path(&book.root, &table_id);
    std::fs::write(&csv_path, "a,b\r\nc,\"d\r\ne\"").unwrap();

    let rows = read_table_data(&book, &table.id).unwrap().rows;

    assert_eq!(
        rows,
        vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string(), "d\r\ne".to_string()],
        ]
    );
}

#[test]
fn table_csv_ending_in_a_newline_has_no_extra_empty_row() {
    let (_dir, book) = book();
    let table = table_note(&book);
    let table_id = NoteId::parse(&table.id).unwrap();
    let csv_path = layout::table_companion_csv_path(&book.root, &table_id);
    std::fs::write(&csv_path, "a,b\nc,d\n").unwrap();

    assert_eq!(
        read_table_data(&book, &table.id).unwrap().rows,
        vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string(), "d".to_string()],
        ]
    );
}

#[test]
fn single_column_table_keeps_a_trailing_empty_row_through_a_save_and_read() {
    let (_dir, book) = book();
    let table = table_note(&book);
    let rows = vec![vec!["a".to_string()], vec![String::new()]];

    save_rows_at_current_revision(&book, &table.id, rows.clone());

    assert_eq!(read_table_data(&book, &table.id).unwrap().rows, rows);
}
