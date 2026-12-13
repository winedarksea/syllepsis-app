// Table notes' cell grids (core app/commands/table_csv.rs). A note with no stored grid reads as
// core's empty 5×3 grid at the "absent" revision; a save is refused when the caller's revision is
// not the current one, so a scenario exercises the same stale-write guard the editor relies on.

const EMPTY_TABLE_ROW_COUNT = 5;
const EMPTY_TABLE_COLUMN_COUNT = 3;
const ABSENT_TABLE_CSV_REVISION = 'absent';

function emptyTableGrid() {
  return Array.from({ length: EMPTY_TABLE_ROW_COUNT }, () => Array(EMPTY_TABLE_COLUMN_COUNT).fill(''));
}

export function tableHandlers(state) {
  // note id → { rows, csvRevision }; per mock backend, so runs never share grids.
  const tablesByNoteId = new Map();
  let nextRevisionNumber = 1;
  return {
    read_table_data: ({ noteId }) => {
      state.noteById(noteId);
      const stored = tablesByNoteId.get(noteId);
      return stored
        ? { rows: stored.rows, csv_revision: stored.csvRevision }
        : { rows: emptyTableGrid(), csv_revision: ABSENT_TABLE_CSV_REVISION };
    },
    save_table_data: ({ noteId, rows, expectedCsvRevision }) => {
      state.noteById(noteId);
      const currentRevision = tablesByNoteId.get(noteId)?.csvRevision ?? ABSENT_TABLE_CSV_REVISION;
      if (currentRevision !== expectedCsvRevision) {
        throw { kind: 'stale_table_data', message: 'the table changed on disk since it was loaded', current_csv_revision: currentRevision };
      }
      const csvRevision = `mock-revision-${nextRevisionNumber++}`;
      tablesByNoteId.set(noteId, { rows, csvRevision });
      return csvRevision;
    },
  };
}
