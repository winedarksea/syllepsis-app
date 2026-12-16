// Shared builders for the import review tests.

import type { ImportBatchSummary, NoteDto, PossibleRepeat } from '../../types';
import { noteboxNoteFixture, type NoteboxNoteFixtureOptions } from '../noteboxTestFixtures';

export function importBatchSummary(overrides: Partial<ImportBatchSummary> & Pick<ImportBatchSummary, 'id'>): ImportBatchSummary {
  return {
    label: 'journal.md',
    imported_at: '2026-12-10T09:00:00Z',
    total_count: 3,
    reviewed_count: 0,
    reviewed: { placed_in_book: 0, kept_as_reference: 0, merged_into_another_note: 0, trashed: 0 },
    uncategorized_count: 0,
    possible_repeats: [],
    ...overrides,
  };
}

export function possibleRepeat(noteId: string, overrides: Partial<PossibleRepeat> = {}): PossibleRepeat {
  return {
    note_id: noteId, match_note_id: 'own', match_title: 'My own note', match_import_label: null,
    match_is_same_pair: false, relation: 'same_text', difference: null, ...overrides,
  };
}

/** A Notebox note filed under import batch `batchId`. */
export function importedNote(batchId: string, options: NoteboxNoteFixtureOptions): NoteDto {
  const note = noteboxNoteFixture(options);
  return {
    ...note,
    metadata: { ...note.metadata, origin: { import_batch: { id: batchId, label: 'journal.md' } } },
  };
}
