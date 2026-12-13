// Test helper: the e2e mock backend (placement mirrors core's plan) opened on House Notes, for the
// Arrange tests. The `vi.mock` factories in each test route api / placementApi calls through
// `arrangeTestBackend.call`, which `openArrangeTestBook` points at a fresh backend.

import { HOUSE_NOTES_BOOK_PATH } from '../../../e2e-mock/fixtures/books/houseNotesBook.js';
import { createMockBackendState } from '../../../e2e-mock/fixtures/mockBackendState.js';
import { createMockHandlerTable, dispatchMockCommand } from '../../../e2e-mock/fixtures/mockHandlerTable.js';
import type { PlacementTarget } from '../../types/placement';

type MockNote = { id: string; title: string };

export const arrangeTestBackend = {
  call: (command: string, _args?: Record<string, unknown>): Promise<unknown> => Promise.reject(new Error(`backend not open: ${command}`)),
  liveNotes: (): MockNote[] => [],
};

export async function openArrangeTestBook(): Promise<void> {
  const state = createMockBackendState();
  const table = createMockHandlerTable(state);
  arrangeTestBackend.call = (command, args = {}) => dispatchMockCommand(table, command, args);
  arrangeTestBackend.liveNotes = () => state.liveNotes();
  await arrangeTestBackend.call('open_book', { path: HOUSE_NOTES_BOOK_PATH });
}

export function noteIdTitled(title: string): string {
  const note = arrangeTestBackend.liveNotes().find((candidate) => candidate.title === title);
  if (!note) throw new Error(`no fixture note titled ${title}`);
  return note.id;
}

/** The placementApi methods Arrange uses, backed by the mock. */
export const arrangeTestPlacementApi = {
  previewNotePlacement: (id: string, target: PlacementTarget, addCategory: string | null) =>
    arrangeTestBackend.call('preview_note_placement', { id, target, addCategory }),
  placeNote: (id: string, target: PlacementTarget, addCategory: string | null) =>
    arrangeTestBackend.call('place_note', { id, target, addCategory }),
};
