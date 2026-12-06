//! Table companion CSV round-trips.

use super::*;

fn table_note(book: &Book) -> NoteDto {
    create_note(book, ObjectType::Table, "table", None).unwrap()
}

#[test]
fn table_cells_keep_carriage_returns_through_a_save_and_read() {
    let (_dir, book) = book();
    let table = table_note(&book);
    let rows = vec![
        vec!["windows\r\nline".to_string(), "lone\rreturn".to_string()],
        vec!["plain".to_string(), "comma, \"quote\"\nnewline".to_string()],
    ];

    save_table_data(&book, &table.id, rows.clone()).unwrap();

    assert_eq!(read_table_data(&book, &table.id).unwrap(), rows);
}

#[test]
fn table_csv_written_with_crlf_line_endings_reads_as_separate_rows() {
    let (_dir, book) = book();
    let table = table_note(&book);
    let table_id = NoteId::parse(&table.id).unwrap();
    let csv_path = layout::table_companion_csv_path(&book.root, &table_id);
    std::fs::write(&csv_path, "a,b\r\nc,\"d\r\ne\"").unwrap();

    let rows = read_table_data(&book, &table.id).unwrap();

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
        read_table_data(&book, &table.id).unwrap(),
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

    save_table_data(&book, &table.id, rows.clone()).unwrap();

    assert_eq!(read_table_data(&book, &table.id).unwrap(), rows);
}
