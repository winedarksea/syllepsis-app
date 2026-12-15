// The excerpt under a collected note's title: the passage, a table's headers and one row, or the
// note's opening. Shared by the collected notes panel and the Graph's selected note.

import { useEffect, useMemo, useState } from 'react';
import { tableNotePreviewRows } from '../components/tableNotePreviewRows';
import { api } from '../lib/api';
import { withoutHiddenMarkup } from '../lib/hiddenMarkup';
import { currentPassageExcerpt, noteExcerpt } from './collectedExcerptText';
import type { LoadedCollectedNote } from './loadCollectedNotes';
import './CollectedNotes.css';

const PASSAGE_NOT_SHOWN_MESSAGE = 'This passage has changed or is hidden since you collected it.';

/** More would be cut off on a phone; a last "…" cell stands for the rest. */
const EXCERPT_TABLE_COLUMNS = 4;

function leadingCells(cells: readonly string[]): string[] {
  return cells.length > EXCERPT_TABLE_COLUMNS ? [...cells.slice(0, EXCERPT_TABLE_COLUMNS), '…'] : [...cells];
}

const TEXTLESS_NOTE_LABELS = { picture: 'Picture', drawing: 'Drawing' } as const;

type TableRowsLoad = { status: 'loading' | 'failed' } | { status: 'loaded'; rows: string[][] };

/** The headers and the row the search matched, else the first. */
function TableExcerpt({ noteId, matchQuery }: { noteId: string; matchQuery: string }) {
  const [load, setLoad] = useState<TableRowsLoad>({ status: 'loading' });
  useEffect(() => {
    let cancelled = false;
    setLoad({ status: 'loading' });
    api.readTableData(noteId)
      .then(({ rows }) => { if (!cancelled) setLoad({ status: 'loaded', rows }); })
      .catch((readError) => {
        console.error('collected table preview failed', readError);
        if (!cancelled) setLoad({ status: 'failed' });
      });
    return () => { cancelled = true; };
  }, [noteId]);
  const preview = useMemo(() => (load.status === 'loaded'
    ? tableNotePreviewRows(load.rows.map((row) => row.map(withoutHiddenMarkup)), matchQuery)
    : null), [load, matchQuery]);

  if (load.status === 'loading') return <span className="collected-excerpt">Loading the table…</span>;
  if (load.status === 'failed') return <span className="collected-excerpt">The table could not be read.</span>;
  if (!preview) return <span className="collected-excerpt">Empty table</span>;
  const row = preview.rows.find((candidate) => candidate.matchesQuery) ?? preview.laterMatchingRow ?? preview.rows[0];
  return (
    // Spans with table roles: this also sits inside the Graph's row button, which may not hold a <table>.
    <span className="collected-table-excerpt" role="table" aria-label="Table preview">
      {[preview.header, ...(row ? [row.cells] : [])].map((cells, rowIndex) => (
        <span key={rowIndex} role="row" className="collected-table-excerpt__row">
          {leadingCells(cells).map((cell, column) => (
            <span key={column} role={rowIndex === 0 ? 'columnheader' : 'cell'} className="collected-table-excerpt__cell">{cell}</span>
          ))}
        </span>
      ))}
    </span>
  );
}

export function CollectedExcerpt({ loaded }: { loaded: LoadedCollectedNote }) {
  const { entry, note, label } = loaded;
  if (note.type === 'table') return <TableExcerpt noteId={note.id} matchQuery={entry.searchQuery} />;
  const passageExcerpt = entry.passage && currentPassageExcerpt(note.body, entry.passage);
  if (passageExcerpt) return <span className="collected-excerpt">{passageExcerpt}</span>;
  if (entry.passage) return <span className="collected-excerpt">{PASSAGE_NOT_SHOWN_MESSAGE}</span>;
  const excerpt = noteExcerpt(note, label)
    ?? (note.type === 'picture' || note.type === 'drawing' ? TEXTLESS_NOTE_LABELS[note.type] : null);
  return excerpt && <span className="collected-excerpt">{excerpt}</span>;
}
