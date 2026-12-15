// One note in a category page, on the shared list-row anatomy (styles/list-row.css): title line,
// preview, then one meta line with the book status first and the date last.

import { useId } from 'react';
import { Icon } from '../components/Icon';
import { listRowDateFor } from '../lib/listRowDate';
import type { ListSortOrder } from '../lib/listSortOrder';
import { derivePreviewText, humanize, noteListTitle } from '../lib/utils';
import type { NoteDto } from '../types';

interface CategoryNoteRowProps {
  note: NoteDto;
  onOpen: (noteId: string) => void;
  /** The list's sort order; the row shows the date it sorts by. */
  sortOrder: ListSortOrder;
  /** The note the writer just came back from creating here: marked so it is easy to spot. */
  justCaptured?: boolean;
}

const ROW_ICON_SIZE_PX = 14;

function bookStatusLabel(note: Pick<NoteDto, 'sorted'>): string {
  return note.sorted ? 'In book' : 'Not in book';
}

export function CategoryNoteRow({ note, onOpen, sortOrder, justCaptured = false }: CategoryNoteRowProps) {
  const rowId = useId();
  const title = noteListTitle(note);
  const preview = note.pin_locked
    ? 'Locked · enter PIN to view'
    : derivePreviewText(note.title, note.summary, note.body);
  const rowDate = listRowDateFor(note, sortOrder);

  return (
    <li className={justCaptured ? 'list-row cv-row cv-row--just-captured' : 'list-row cv-row'}>
      <button
        type="button"
        className="list-row__body"
        onClick={() => onOpen(note.id)}
        aria-labelledby={`${rowId}-title`}
        aria-describedby={`${rowId}-meta${preview ? ` ${rowId}-preview` : ''}`}
      >
        <span className="list-row__heading">
          <span className="list-row__title" id={`${rowId}-title`}>{title}</span>
          {note.pin_locked && <Icon name="lock" size={ROW_ICON_SIZE_PX} title="PIN-locked" />}
        </span>
        {preview && <span className="list-row__preview" id={`${rowId}-preview`}>{preview}</span>}
        <span className="list-row__meta-line" id={`${rowId}-meta`}>
          <span className={note.sorted ? 'cv-status-in-book' : 'cv-status-not-in-book'}>
            {bookStatusLabel(note)}
          </span>
          {note.type !== 'note' && <span>{humanize(note.type)}</span>}
          {rowDate && <time className="list-row__date" dateTime={rowDate.iso}>{rowDate.text}</time>}
        </span>
      </button>
    </li>
  );
}
