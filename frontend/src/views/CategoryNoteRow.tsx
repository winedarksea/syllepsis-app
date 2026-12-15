// One note in a category page, on the shared list-row anatomy (styles/list-row.css): title line,
// next unchecked item or preview, then the facts line with the date last.

import { useId } from 'react';
import { Icon } from '../components/Icon';
import { ListRowMetaLine } from '../components/ListRowMetaLine';
import { listRowDateFor } from '../lib/listRowDate';
import type { ListSortOrder } from '../lib/listSortOrder';
import { humanize, noteListTitle } from '../lib/utils';
import type { NoteDto } from '../types';
import { noteRowDue, noteRowText } from './notebox/noteRowText';
import { noteAwaitsPlacement, noteBookStandingLabel, noteIsTask, taskIsFinished } from './noteboxNoteState';
import { TASK_STATUS_LABELS } from './tasks/taskModel';

interface CategoryNoteRowProps {
  note: NoteDto;
  onOpen: (noteId: string) => void;
  /** The list's sort order; the row shows the date it sorts by. */
  sortOrder: ListSortOrder;
  /** The note the writer just came back from creating here: marked so it is easy to spot. */
  justCaptured?: boolean;
}

const ROW_ICON_SIZE_PX = 14;

/** Colours the standing; a note kept outside the manuscript needs nothing, so it stays plain. */
function bookStandingClassName(note: NoteDto): string | undefined {
  if (note.sorted) return 'cv-status-in-book';
  return noteAwaitsPlacement(note) ? 'cv-status-not-in-book' : undefined;
}

const NO_CATEGORIES: readonly string[] = [];

export function CategoryNoteRow({ note, onOpen, sortOrder, justCaptured = false }: CategoryNoteRowProps) {
  const rowId = useId();
  const title = noteListTitle(note);
  const { secondLine, progress } = noteRowText(note);
  const due = noteRowDue(note, sortOrder);
  // Sorted by due date, the due fact is the row's date.
  const rowDate = sortOrder.field === 'due' ? null : listRowDateFor(note, sortOrder);

  return (
    <li className={justCaptured ? 'list-row cv-row cv-row--just-captured' : 'list-row cv-row'}>
      <button
        type="button"
        className="list-row__body"
        onClick={() => onOpen(note.id)}
        aria-labelledby={`${rowId}-title`}
        aria-describedby={`${rowId}-meta${secondLine ? ` ${rowId}-preview` : ''}`}
      >
        <span className="list-row__heading">
          <span className="list-row__title" id={`${rowId}-title`}>{title}</span>
          {note.pin_locked && <Icon name="lock" size={ROW_ICON_SIZE_PX} title="PIN-locked" />}
        </span>
        {secondLine && <span className="list-row__preview" id={`${rowId}-preview`}>{secondLine}</span>}
        {/* No categories: the page is one category. */}
        <ListRowMetaLine id={`${rowId}-meta`} categories={NO_CATEGORIES} date={rowDate}>
          {noteIsTask(note) && taskIsFinished(note) && <span>{TASK_STATUS_LABELS[note.metadata.status ?? 'none']}</span>}
          {progress && <span>{progress}</span>}
          {due && <time dateTime={due.iso}>{due.text}</time>}
          <span className={bookStandingClassName(note)}>{noteBookStandingLabel(note)}</span>
          {note.type !== 'note' && <span>{humanize(note.type)}</span>}
        </ListRowMetaLine>
      </button>
    </li>
  );
}
