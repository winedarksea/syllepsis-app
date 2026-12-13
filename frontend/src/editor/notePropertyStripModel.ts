// What the editor's property strip shows for a note, kept apart from the component so the rules
// (which fields appear when) are unit-testable without rendering.

import { checklistProgress } from '../lib/checklistProgress';
import { noteIsTask } from '../lib/taskStatusDates';
import { humanize } from '../lib/utils';
import type { ChecklistProgress, NoteDto } from '../types';

export const NO_STATUS_LABEL = 'No status';
export const PLACE_IN_BOOK_SHORT_LABEL = 'Place…';
export const PLACE_IN_BOOK_LABEL = 'Place in book…';
export const MOVE_IN_BOOK_LABEL = 'Move in book…';
export const REMOVE_FROM_BOOK_LABEL = 'Remove from book…';

export interface NotePropertyStripFields {
  statusLabel: string;
  /** Due is a task field: shown for tasks, or for any note that already has one. */
  showDueDate: boolean;
  /** `YYYY-MM-DD` for the date input, '' when unset or only relative to another note. */
  dueDateValue: string;
  /** Null when the body has no counted checklist item or cannot be read (PIN-locked). */
  progress: ChecklistProgress | null;
}

/** `bodyMarkdown` is the live (possibly unsaved) body, or null when it is not readable. */
export function notePropertyStripFields(note: NoteDto, bodyMarkdown: string | null): NotePropertyStripFields {
  const due = note.metadata.dates.due;
  const progress = bodyMarkdown === null ? null : checklistProgress(bodyMarkdown);
  return {
    statusLabel: note.metadata.status ? humanize(note.metadata.status) : NO_STATUS_LABEL,
    showDueDate: noteIsTask(note) || Boolean(due),
    dueDateValue: due?.date ? due.date.slice(0, 10) : '',
    progress: progress && progress.total > 0 ? progress : null,
  };
}

/** "2 of 3 checklist items done": the accessible name of the visible "2/3". */
export function describeChecklistProgress(progress: ChecklistProgress): string {
  return `${progress.done} of ${progress.total} checklist items done`;
}
