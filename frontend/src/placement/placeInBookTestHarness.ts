// Test harness for the "Place in book" dialog: a fake backend behind the mocked tauri `invoke`
// (each test file mocks '@tauri-apps/api/core'), fixtures, and helpers to open the dialog.

import { act, render, screen } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { createElement } from 'react';
import type { Mock } from 'vitest';
import { useStore } from '../lib/store';
import type { CategoryListing, NoteDto, PriorEdge } from '../types';
import type {
  NoteRemovalPreview, PlaceNoteResult, PlacementPreview, PlacementTargetNote,
} from '../types/placement';
import { PlaceInBookDialogHost } from './PlaceInBookDialogHost';
import { requestPlaceInBook, usePlaceInBookDialogStore } from './placeInBookDialogStore';
import type { PlaceInBookOutcome, PlaceInBookRequest } from './placeInBookTypes';
import { FINE_POINTER_MEDIA_QUERY } from './placementDialogConfig';
import { forgetRecentPlacementTargets } from './recentPlacementTargets';

export const PLACED_NOTE_ID = 'n-placed';

/** Commands that change the book; none may run before the writer confirms. */
export const BOOK_WRITE_COMMANDS = [
  'place_note', 'remove_note_from_book', 'add_note_category', 'update_note',
];

type CommandHandler = (args: Record<string, unknown>) => unknown;

export function noteFixture(id: string, title: string, options: { prior?: PriorEdge | null; categories?: string[] } = {}): NoteDto {
  return {
    id,
    type: 'note',
    title,
    summary: '',
    body: '',
    categories: options.categories ?? [],
    prior: options.prior ?? null,
    sorted: options.prior != null,
    metadata: {
      classification: {
        kind: 'note', basis: 'none', checkability: 'none', stability: 'evolving',
        priority: 'standard', starred: false, stylistic_elements: [],
      },
      dates: { created: '2024-01-01T00:00:00Z', updated: '2024-01-02T00:00:00Z' },
      authorship: {},
      lifecycle: {},
      packs: {},
      kanban: {},
    },
  };
}

export function categoryFixture(name: string, longName: string): CategoryListing {
  return { name, long_name: longName, hidden_in_lists: false, heading_level: 2 } as CategoryListing;
}

export const BOOK_TARGETS: PlacementTargetNote[] = [
  { id: 'n-hall', title: 'Hallway', chapter_path: ['House'], excerpt: '' },
  { id: 'n-kitchen', title: 'Kitchen', chapter_path: ['House'], excerpt: '' },
  { id: 'n-beds', title: 'Raised beds', chapter_path: ['Garden'], excerpt: '' },
];

export function placementPreviewFixture(overrides: Partial<PlacementPreview> = {}): PlacementPreview {
  return {
    previous: { id: 'n-kitchen', title: 'Kitchen' },
    next: { id: 'n-pantry', title: 'Pantry' },
    chapter_path: ['House'],
    newly_following: [],
    shown_in_book_view: true,
    refusal_reason: null,
    ...overrides,
  };
}

export function removalPreviewFixture(overrides: Partial<NoteRemovalPreview> = {}): NoteRemovalPreview {
  return { leaving_book: [], reattached: [], hidden_reattached_note_count: 0, refusal_reason: null, ...overrides };
}

export function placeNoteResultFixture(overrides: Partial<PlaceNoteResult> = {}): PlaceNoteResult {
  return { note: noteFixture(PLACED_NOTE_ID, 'Boiler', { prior: { target: { note: 'n-kitchen' }, kind: 'new_paragraph' } }), repositioned_note_ids: [], warnings: [], ...overrides };
}

const mockedInvoke = invoke as unknown as Mock;

/** Install the fake backend. Defaults: the placed note is not in the book, three targets, a
 * neutral preview; `handlers` override per command. */
export function installFakeBackend(handlers: Record<string, CommandHandler> = {}, placedNote = noteFixture(PLACED_NOTE_ID, 'Boiler')) {
  const defaults: Record<string, CommandHandler> = {
    get_note: () => placedNote,
    placement_targets: () => BOOK_TARGETS,
    preview_note_placement: () => placementPreviewFixture(),
    preview_note_removal: () => removalPreviewFixture(),
    place_note: () => placeNoteResultFixture(),
    remove_note_from_book: () => ({ saved_note_ids: [PLACED_NOTE_ID], removed_note_ids: [PLACED_NOTE_ID], warnings: [] }),
  };
  const merged = { ...defaults, ...handlers };
  mockedInvoke.mockReset();
  mockedInvoke.mockImplementation(async (command: string, args: Record<string, unknown> = {}) => {
    const handler = merged[command];
    if (!handler) throw new Error(`unexpected command ${command}`);
    return handler(args);
  });
}

export function invokedCommands(): string[] {
  return mockedInvoke.mock.calls.map((call) => call[0] as string);
}

export function invokedArgs(command: string): Record<string, unknown>[] {
  return mockedInvoke.mock.calls.filter((call) => call[0] === command).map((call) => call[1] as Record<string, unknown>);
}

export function writeCommandsInvoked(): string[] {
  return invokedCommands().filter((command) => BOOK_WRITE_COMMANDS.includes(command));
}

export function setStoreCategories(categories: CategoryListing[]) {
  useStore.getState().setCategories(categories);
}

export function renderPlaceInBookHost() {
  return render(createElement(PlaceInBookDialogHost));
}

export function openPlaceInBook(request: Partial<PlaceInBookRequest> = {}): Promise<PlaceInBookOutcome> {
  let outcome!: Promise<PlaceInBookOutcome>;
  act(() => { outcome = requestPlaceInBook({ noteId: PLACED_NOTE_ID, ...request }); });
  return outcome;
}

/** Cancels pending requests and forgets this session's recently used targets. */
export function resetPlaceInBookStore() {
  usePlaceInBookDialogStore.getState().cancelAllPendingRequests();
  forgetRecentPlacementTargets();
}

/** The dialog once the note and targets have loaded. The picker's listbox is only there when the
 * dialog did not open on a target (see usePlacementLocationDisclosure). */
export async function findLoadedDialog(name: string | RegExp = /in book/) {
  const dialog = await screen.findByRole('dialog', { name });
  await screen.findByText(/· (In book|Not in book)/);
  return dialog;
}

/** Stub matchMedia so `(pointer: fine)` answers `finePointer`; returns the restore. */
export function stubPointerMediaQuery(finePointer: boolean): () => void {
  const original = window.matchMedia;
  window.matchMedia = ((query: string) => ({
    matches: query === FINE_POINTER_MEDIA_QUERY ? finePointer : false,
    media: query,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  })) as typeof window.matchMedia;
  return () => { window.matchMedia = original; };
}

export function primaryButton(name: string | RegExp) {
  return screen.getByRole('button', { name });
}

/** Resolve-later promises for a command, in request order. */
export function deferredReplies<Reply>() {
  const pending: Array<(reply: Reply) => void> = [];
  return {
    handler: () => new Promise<Reply>((resolve) => { pending.push(resolve); }),
    pendingCount: () => pending.length,
    resolve: (index: number, reply: Reply) => pending[index](reply),
  };
}
