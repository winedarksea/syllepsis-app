// The date a note list row shows last on its meta line: the date the list is sorted by, so the
// visible dates explain the order. Shared by the Category view and the Notebox.

import { formatCompactListDate, formatListDate } from './formatDate';
import { LIST_SORT_FIELD_LABELS, noteDateString, type ListSortOrder } from './listSortOrder';
import type { NoteDto, TimelineDateField } from '../types';

export interface ListRowDate {
  /** Which date this is, e.g. "Updated" or "Due". */
  label: string;
  /** The stored date string, for `<time dateTime>`. */
  iso: string;
  /** Visible text, e.g. "Updated Dec 3, 2026". */
  text: string;
  /** The same date where the row is narrow, e.g. "Dec 3"; the sort menu names the field. */
  compactText: string;
}

/** A title order has no date of its own, so rows then show when the note last changed. */
const DATE_FIELD_SHOWN_FOR_TITLE_ORDER: TimelineDateField = 'updated';

/** Null when the note has no (parseable) date for the order's field: the row omits the date. */
export function listRowDateFor(note: NoteDto, order: ListSortOrder): ListRowDate | null {
  const field = order.field === 'title' ? DATE_FIELD_SHOWN_FOR_TITLE_ORDER : order.field;
  const iso = noteDateString(note, field);
  const formatted = formatListDate(iso);
  if (!iso || !formatted) return null;
  const label = LIST_SORT_FIELD_LABELS[field];
  return { label, iso, text: `${label} ${formatted}`, compactText: formatCompactListDate(iso) ?? formatted };
}
