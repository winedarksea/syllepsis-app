// Plain-language lines for the Settings search API panel: what the open book serves to clients
// and what it withholds. Pure, so the wording is unit-tested without rendering.

import type { SearchApiBookVisibility } from '../../types';

function countOf(count: number, singular: string, plural: string): string {
  return `${count} ${count === 1 ? singular : plural}`;
}

export function servedNotesLine(visibility: SearchApiBookVisibility): string {
  return `Clients can read ${countOf(visibility.served_note_count, 'note', 'notes')} from “${visibility.book_name}”.`;
}

/** One phrase per non-zero withheld reason, in the backend's precedence order. */
export function withheldNotePhrases(visibility: SearchApiBookVisibility): string[] {
  const reasons: [number, string][] = [
    [visibility.withheld_pin_locked_count, 'PIN-locked'],
    [visibility.withheld_excluded_from_search_count, 'excluded from search'],
    [visibility.withheld_by_category_count, 'hidden or excluded by a category'],
    [visibility.withheld_archived_hidden_or_trashed_count, 'archived, hidden or in the Trash'],
  ];
  return reasons.filter(([count]) => count > 0).map(([count, reason]) => `${count} ${reason}`);
}

export function withheldNotesLine(visibility: SearchApiBookVisibility): string {
  const phrases = withheldNotePhrases(visibility);
  if (phrases.length === 0) return 'No notes are withheld.';
  return `Withheld, never served or searched: ${phrases.join(', ')}.`;
}
