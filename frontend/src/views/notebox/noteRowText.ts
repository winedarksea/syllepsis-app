// What a note row says under its title, shared by the Notebox and Category rows: one meaningful
// next line (the next unchecked item, or the prose preview, never a checklist run together), how
// far its checklist is, and its due date while that still matters.

import { bodyWithoutChecklistItems, noteChecklistSummary } from '../../lib/checklistProgress';
import { formatCompactListDate } from '../../lib/formatDate';
import { withoutHiddenMarkup } from '../../lib/hiddenMarkup';
import type { ListSortOrder } from '../../lib/listSortOrder';
import { derivePreviewText, displayTitle, markdownToPlainPreview, noteListTitle } from '../../lib/utils';
import type { NoteDto } from '../../types';
import { noteIsTask, taskIsFinished } from '../noteboxNoteState';

const LOCKED_NOTE_PREVIEW = 'Locked · enter PIN to view';

export interface NoteRowText {
  /** The line under the title; null when there is nothing to add. */
  secondLine: string | null;
  /** "1 of 3 done"; null without a checklist and for finished work, where Done says it. */
  progress: string | null;
}

export interface NoteRowDue {
  /** The stored date, for `<time dateTime>`. */
  iso: string;
  /** "Due Dec 16", or "Was due Dec 16" for finished work; the year only when it is not this one. */
  text: string;
  /** False for finished work: the date only explains the row's place in the list. */
  toActOn: boolean;
}

/** The prose of a checklist note. The title may be borrowed from the body's first line, so it is
 * compared with what the remaining body would lend: if its line went with the checklist, no
 * other line is left out in its place. */
function proseBesideChecklist(note: NoteDto): string | null {
  const shownTitle = noteListTitle(note);
  const prose = bodyWithoutChecklistItems(note.body);
  const titleLineRemains = displayTitle(note.title, note.summary, prose) === shownTitle;
  return derivePreviewText(titleLineRemains ? note.title : shownTitle, note.summary, prose) ?? null;
}

export function noteRowText(note: NoteDto): NoteRowText {
  if (note.pin_locked) return { secondLine: LOCKED_NOTE_PREVIEW, progress: null };
  const checklist = noteChecklistSummary(note);
  if (!checklist) return { secondLine: derivePreviewText(note.title, note.summary, note.body) ?? null, progress: null };
  if (taskIsFinished(note)) return { secondLine: proseBesideChecklist(note), progress: null };

  const progress = `${checklist.done} of ${checklist.total} done`;
  const nextItemMarkdown = checklist.next_open_item ?? '';
  const nextItem = markdownToPlainPreview(withoutHiddenMarkup(nextItemMarkdown));
  // An untitled note can take its title from this very item; saying it twice adds nothing.
  const titleNamesNextItem = displayTitle('', '', nextItemMarkdown) === noteListTitle(note);
  return {
    secondLine: nextItem && !titleNamesNextItem ? `Next · ${nextItem}` : proseBesideChecklist(note),
    progress,
  };
}

/** "Due Dec 16" for open tasks. While the list is sorted by due date every note with one states it
 * (the row then shows no separate date), so the order explains itself: finished work reads "Was
 * due Dec 16", and has no due date to act on in any other order. */
export function noteRowDue(note: NoteDto, sortOrder: ListSortOrder): NoteRowDue | null {
  const toActOn = !taskIsFinished(note);
  if (sortOrder.field !== 'due' && !(toActOn && noteIsTask(note))) return null;
  const iso = note.metadata.dates.due?.date;
  const dueDate = formatCompactListDate(iso);
  return iso && dueDate ? { iso, text: `${toActOn ? 'Due' : 'Was due'} ${dueDate}`, toActOn } : null;
}
