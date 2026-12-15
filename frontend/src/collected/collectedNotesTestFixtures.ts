import type { NoteDto, SearchHitPassage } from '../types';

/** A plain note as get_note returns it; override fields per test. */
export function collectableNote(id: string, title: string, overrides: Partial<NoteDto> = {}): NoteDto {
  return {
    id, title, type: 'note', summary: '', body: '', categories: [], prior: null, location: null, asset: null,
    sorted: false, metadata: { dates: { created: '', updated: '' } }, pin_locked: false, unlocked: false,
    hidden_by_categories: [], ...overrides,
  } as unknown as NoteDto;
}

export function collectedPassage(overrides: Partial<SearchHitPassage> = {}): SearchHitPassage {
  return {
    heading: 'Trial 17', heading_slug: 'trial-17', quote: 'The bias persisted after leveling.',
    excerpt: 'The bias persisted after leveling. Brackets were level.', match_kind: 'literal', ...overrides,
  };
}

export const JOURNAL_BODY = '## Trial 14\n\nSlipped.\n\n## Trial 17\n\nThe bias persisted after leveling. Brackets were level.';
