import { describe, expect, it } from 'vitest';
import type { SearchApiBookVisibility } from '../../types';
import { servedNotesLine, withheldNotePhrases, withheldNotesLine } from './searchApiVisibility';

function visibility(overrides: Partial<SearchApiBookVisibility> = {}): SearchApiBookVisibility {
  return {
    book_name: 'Journal',
    served_note_count: 12,
    withheld_pin_locked_count: 0,
    withheld_excluded_from_search_count: 0,
    withheld_by_category_count: 0,
    withheld_archived_hidden_or_trashed_count: 0,
    ...overrides,
  };
}

describe('search API visibility wording', () => {
  it('names the book and pluralises the served count', () => {
    expect(servedNotesLine(visibility())).toBe('Clients can read 12 notes from “Journal”.');
    expect(servedNotesLine(visibility({ served_note_count: 1 }))).toBe('Clients can read 1 note from “Journal”.');
  });

  it('lists only the reasons that withhold something, in precedence order', () => {
    const phrases = withheldNotePhrases(visibility({ withheld_pin_locked_count: 2, withheld_by_category_count: 1 }));
    expect(phrases).toEqual(['2 PIN-locked', '1 hidden or excluded by a category']);
  });

  it('says plainly when nothing is withheld', () => {
    expect(withheldNotesLine(visibility())).toBe('No notes are withheld.');
  });
});
