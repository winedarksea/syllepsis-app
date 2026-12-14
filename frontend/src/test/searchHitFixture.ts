import type { SearchHit } from '../types';

/** A plain current-book note hit; override fields per test. */
export function searchHit(noteId: string, title: string, overrides: Partial<SearchHit> = {}): SearchHit {
  return {
    note_id: noteId,
    title,
    summary: '',
    snippet: '',
    first_line: '',
    categories: [],
    score: 1,
    relevance: 0.74,
    ranking_signals: { exact: 1, bm25: 1, vector: 0, total: 1, vector_similarity: 0 },
    object_type: 'note',
    classification: 'note',
    updated: new Date().toISOString(),
    starred: false,
    body_len: 10,
    status: null,
    archived: false,
    marked_for_deletion_at: null,
    passages: [],
    source: null,
    ...overrides,
  };
}
