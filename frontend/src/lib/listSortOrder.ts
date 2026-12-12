// Shared sort order for note lists (Notebox, Category view): the field/direction model, the
// comparator, and the labels the sort control shows. Persistence lives in listSortPreferenceStore.

import { noteListTitle, UNTITLED_DISPLAY_TITLE } from './utils';
import type { NoteDto, TimelineDateField } from '../types';

export type ListSortField = TimelineDateField | 'title';
export type ListSortDirection = 'asc' | 'desc';

export interface ListSortOrder {
  field: ListSortField;
  direction: ListSortDirection;
}

/** Views that keep their own sort preference. */
export type ListSortView = 'notebox' | 'category';

/** Shown first in the menu: the everyday orders. */
export const PRIMARY_LIST_SORT_FIELDS: readonly ListSortField[] = ['updated', 'created', 'title'];
/** Shown below a separator: only task notes carry these dates. */
export const TASK_DATE_LIST_SORT_FIELDS: readonly ListSortField[] = ['scheduled', 'started', 'due', 'completed'];
export const ALL_LIST_SORT_FIELDS: readonly ListSortField[] = [...PRIMARY_LIST_SORT_FIELDS, ...TASK_DATE_LIST_SORT_FIELDS];
export const LIST_SORT_DIRECTIONS: readonly ListSortDirection[] = ['desc', 'asc'];

export const LIST_SORT_FIELD_LABELS: Record<ListSortField, string> = {
  updated: 'Updated',
  created: 'Created',
  title: 'Title',
  scheduled: 'Scheduled',
  started: 'Started',
  due: 'Due',
  completed: 'Completed',
};

const DATE_DIRECTION_LABELS: Record<ListSortDirection, string> = { desc: 'Latest first', asc: 'Earliest first' };
const TITLE_DIRECTION_LABELS: Record<ListSortDirection, string> = { asc: 'A–Z', desc: 'Z–A' };
const TITLE_DIRECTION_LONG_LABELS: Record<ListSortDirection, string> = { asc: 'A to Z', desc: 'Z to A' };
const DATE_DIRECTION_ARROWS: Record<ListSortDirection, string> = { desc: '↓', asc: '↑' };

export const DEFAULT_LIST_SORT_ORDER: ListSortOrder = { field: 'updated', direction: 'desc' };

export const DEFAULT_LIST_SORT_ORDER_BY_VIEW: Record<ListSortView, ListSortOrder> = {
  notebox: DEFAULT_LIST_SORT_ORDER,
  category: DEFAULT_LIST_SORT_ORDER,
};

/** The direction a field starts in when the user switches to it from a field of the other kind. */
const NATURAL_DIRECTION_BY_FIELD_KIND = { title: 'asc', date: 'desc' } as const satisfies Record<string, ListSortDirection>;

export function isListSortField(value: unknown): value is ListSortField {
  return typeof value === 'string' && (ALL_LIST_SORT_FIELDS as readonly string[]).includes(value);
}

export function isListSortDirection(value: unknown): value is ListSortDirection {
  return value === 'asc' || value === 'desc';
}

/** Labels for the direction choices of `field` ("Latest first" or "A–Z"). */
export function listSortDirectionLabel(field: ListSortField, direction: ListSortDirection): string {
  return field === 'title' ? TITLE_DIRECTION_LABELS[direction] : DATE_DIRECTION_LABELS[direction];
}

/**
 * The order after picking `field`. Moving between two date fields keeps the direction; moving
 * between title and a date resets it, because "latest first" and "Z–A" mean unrelated things.
 */
export function withListSortField(current: ListSortOrder, field: ListSortField): ListSortOrder {
  if (current.field === field) return current;
  const crossesKind = (current.field === 'title') !== (field === 'title');
  if (!crossesKind) return { field, direction: current.direction };
  return { field, direction: field === 'title' ? NATURAL_DIRECTION_BY_FIELD_KIND.title : NATURAL_DIRECTION_BY_FIELD_KIND.date };
}

export interface ListSortOrderDescription {
  /** Compact trigger text, e.g. "Updated ↓" or "Title A–Z". */
  shortLabel: string;
  /** Screen-reader text, e.g. "Sorted by updated, latest first". */
  accessibleLabel: string;
}

export function describeSortOrder(order: ListSortOrder): ListSortOrderDescription {
  const fieldLabel = LIST_SORT_FIELD_LABELS[order.field];
  if (order.field === 'title') {
    return {
      shortLabel: `${fieldLabel} ${TITLE_DIRECTION_LABELS[order.direction]}`,
      accessibleLabel: `Sorted by title, ${TITLE_DIRECTION_LONG_LABELS[order.direction]}`,
    };
  }
  return {
    shortLabel: `${fieldLabel} ${DATE_DIRECTION_ARROWS[order.direction]}`,
    accessibleLabel: `Sorted by ${fieldLabel.toLowerCase()}, ${DATE_DIRECTION_LABELS[order.direction].toLowerCase()}`,
  };
}

/** The note's raw `field` date string (a task date's pinned `date`); undefined when absent. */
export function noteDateString(note: NoteDto, field: TimelineDateField): string | undefined {
  const dates = note.metadata.dates;
  return field === 'created' || field === 'updated' ? dates[field] : dates[field]?.date;
}

/**
 * Milliseconds for the note's `field` date; null when absent or unparseable. A relative-only task
 * date (no pinned `date`) is also null and sorts last: resolving it needs the anchor note, which a
 * list comparator does not have, and this matches the Notebox's previous behaviour.
 */
export function noteSortTimestamp(note: NoteDto, field: TimelineDateField): number | null {
  const raw = noteDateString(note, field);
  if (!raw) return null;
  const parsed = Date.parse(raw);
  return Number.isNaN(parsed) ? null : parsed;
}

const titleCollator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

/** Missing values always sort last, whichever direction is chosen: an untitled or undated note is never "first". */
function compareWithMissingLast<T>(a: T | null, b: T | null, compare: (a: T, b: T) => number, sign: number): number {
  if (a === null && b === null) return 0;
  if (a === null) return 1;
  if (b === null) return -1;
  return compare(a, b) * sign;
}

/** The title the row shows (see noteListTitle), so Title A–Z matches what the user reads; null when untitled. */
function noteListTitleOrNull(note: NoteDto): string | null {
  const shown = noteListTitle(note).trim();
  return shown === '' || shown === UNTITLED_DISPLAY_TITLE ? null : shown;
}

/** Ties (equal keys or both missing) fall back to most recently updated, then id, so the order is stable across refreshes. */
function compareByTieBreak(a: NoteDto, b: NoteDto): number {
  const byUpdated = compareWithMissingLast(noteSortTimestamp(a, 'updated'), noteSortTimestamp(b, 'updated'), (x, y) => x - y, -1);
  if (byUpdated !== 0) return byUpdated;
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

export function compareNotesBy(order: ListSortOrder): (a: NoteDto, b: NoteDto) => number {
  const sign = order.direction === 'asc' ? 1 : -1;
  return (a, b) => {
    const primary = order.field === 'title'
      ? compareWithMissingLast(noteListTitleOrNull(a), noteListTitleOrNull(b), titleCollator.compare, sign)
      : compareWithMissingLast(noteSortTimestamp(a, order.field), noteSortTimestamp(b, order.field), (x, y) => x - y, sign);
    return primary !== 0 ? primary : compareByTieBreak(a, b);
  };
}
