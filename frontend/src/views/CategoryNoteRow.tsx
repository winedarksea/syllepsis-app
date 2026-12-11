// One note in a category page, on the shared list-row primitive (styles/list-row.css).

import { useId } from 'react';
import { Icon } from '../components/Icon';
import { formatListDate } from '../lib/formatDate';
import { derivePreviewText, displayTitle, humanize } from '../lib/utils';
import type { NoteDto } from '../types';

interface CategoryNoteRowProps {
  note: NoteDto;
  onOpen: (noteId: string) => void;
}

export function CategoryNoteRow({ note, onOpen }: CategoryNoteRowProps) {
  const rowId = useId();
  const title = note.pin_locked ? displayTitle(note.title) : displayTitle(note.title, note.summary, note.body);
  const preview = note.pin_locked
    ? 'Locked · enter PIN to view'
    : derivePreviewText(note.title, note.summary, note.body);
  const updatedDate = formatListDate(note.metadata.dates.updated);

  return (
    <li className="list-row cv-row">
      <button
        type="button"
        className="list-row__body"
        onClick={() => onOpen(note.id)}
        aria-labelledby={`${rowId}-title`}
        aria-describedby={`${rowId}-meta${preview ? ` ${rowId}-preview` : ''}`}
      >
        <span className="cv-row-heading">
          <span className="list-row__title" id={`${rowId}-title`}>{title}</span>
          {note.pin_locked && <Icon name="lock" size={14} title="PIN-locked" />}
        </span>
        {preview && <span className="list-row__preview" id={`${rowId}-preview`}>{preview}</span>}
        <span className="list-row__meta cv-row-meta" id={`${rowId}-meta`}>
          <span className={note.sorted ? 'cv-status cv-status-done' : 'cv-status cv-status-pending'}>
            <Icon name={note.sorted ? 'check_circle' : 'radio_button_unchecked'} size={14} />
            {note.sorted ? 'Sorted' : 'Unsorted'}
          </span>
          {note.type !== 'note' && <span>{humanize(note.type)}</span>}
          {updatedDate && (
            <time className="cv-row-date" dateTime={note.metadata.dates.updated}>Updated {updatedDate}</time>
          )}
        </span>
      </button>
    </li>
  );
}
