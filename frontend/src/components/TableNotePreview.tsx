// A table note in a peek: its header and first rows, read-only, so a reader can tell which table
// it is without leaving the note in hand. Wide tables scroll inside their own box (.prose table).

import { useEffect, useMemo, useState } from 'react';
import { api } from '../lib/api';
import { describeError, type DescribedError } from '../lib/describeError';
import { DescribedErrorMessage } from './DescribedErrorMessage';
import { tableNotePreviewRows, type TableNotePreviewRows, type TablePreviewRow } from './tableNotePreviewRows';
import './TableNotePreview.css';

type TableLoad =
  | { status: 'loading' }
  | { status: 'loaded'; rows: string[][] }
  | { status: 'failed'; error: DescribedError };

/** "Showing 5 of 24 rows and 8 of 12 columns."; null when everything is shown. */
function partialTableText({ header, rows, totalRowCount, totalColumnCount }: TableNotePreviewRows): string | null {
  const parts = [
    rows.length < totalRowCount && `${rows.length} of ${totalRowCount} rows`,
    header.length < totalColumnCount && `${header.length} of ${totalColumnCount} columns`,
  ].filter(Boolean);
  return parts.length > 0 ? `Showing ${parts.join(' and ')}. Open the note to see the rest.` : null;
}

function PreviewRow({ row }: { row: TablePreviewRow }) {
  return (
    <tr className={row.matchesQuery ? 'table-note-preview-match' : undefined}>
      {row.cells.map((cell, column) => <td key={column}>{cell}</td>)}
    </tr>
  );
}

export function TableNotePreview({ noteId, matchQuery }: { noteId: string; matchQuery: string }) {
  const [load, setLoad] = useState<TableLoad>({ status: 'loading' });
  useEffect(() => {
    let cancelled = false;
    setLoad({ status: 'loading' });
    api.readTableData(noteId)
      .then(({ rows }) => { if (!cancelled) setLoad({ status: 'loaded', rows }); })
      .catch((error) => { if (!cancelled) setLoad({ status: 'failed', error: describeError(error) }); });
    return () => { cancelled = true; };
  }, [noteId]);
  const preview = useMemo(
    () => (load.status === 'loaded' ? tableNotePreviewRows(load.rows, matchQuery) : null),
    [load, matchQuery],
  );

  if (load.status === 'loading') return <p className="note-peek-notice" role="status">Loading the table…</p>;
  if (load.status === 'failed') return <DescribedErrorMessage error={load.error} prefix="Could not load this table: " />;
  if (!preview) return <p className="note-peek-notice">This table is empty.</p>;
  const partialText = partialTableText(preview);
  return (
    <div className="table-note-preview prose">
      {/* Focusable so a wide table can be scrolled from the keyboard. */}
      <table tabIndex={0} aria-label="Table preview">
        <thead><tr>{preview.header.map((cell, column) => <th key={column} scope="col">{cell}</th>)}</tr></thead>
        <tbody>
          {preview.rows.map((row) => <PreviewRow key={row.rowNumber} row={row} />)}
          {preview.laterMatchingRow && <>
            <tr className="table-note-preview-gap">
              <td colSpan={preview.header.length}>Row {preview.laterMatchingRow.rowNumber} matches your search</td>
            </tr>
            <PreviewRow row={preview.laterMatchingRow} />
          </>}
        </tbody>
      </table>
      {partialText && <p className="note-peek-notice">{partialText}</p>}
    </div>
  );
}
