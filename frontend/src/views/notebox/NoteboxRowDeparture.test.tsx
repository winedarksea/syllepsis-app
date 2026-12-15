// A row leaving the list under the writer's hand: a double click acts on one note once, and a
// keyboard user's focus goes to the neighbouring row instead of falling to the page body.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { dropHeldListView } from '../../lib/heldListViewStore';
import { placementApi } from '../../lib/placementApi';
import { useStore } from '../../lib/store';
import { useToastStore } from '../../lib/toastStore';
import { requestPlaceInBook } from '../../placement';
import type { PlaceInBookOutcome } from '../../placement/placeInBookTypes';
import type { BookConfig, BookInfo, NoteDto } from '../../types';
import { memoryLocalStorage, noteboxNoteFixture } from '../noteboxTestFixtures';
import { UnsortedQueue } from '../UnsortedQueue';
import { ROW_SHIFT_CLICK_GUARD_MS } from './useRowDeparture';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(),
    importBatches: vi.fn(async () => []),
    sidebarSummary: vi.fn(async () => ({ categories: [], unsorted_note_count: 0, category_note_counts: {} })),
    getBookConfig: vi.fn(),
    setNoteReferenceOnly: vi.fn(),
  },
}));
vi.mock('../../lib/placementApi', () => ({ placementApi: { placementSuggestions: vi.fn() } }));
vi.mock('../../placement', async (importOriginal) => ({
  ...await importOriginal<typeof import('../../placement')>(), requestPlaceInBook: vi.fn(),
}));

const TITLES = ['Alpha', 'Beta', 'Gamma'];
let notes: NoteDto[] = [];

const keepButton = (title: string) => screen.getByRole('button', { name: `Keep as reference: ${title}` });
const placeButton = (title: string) => screen.getByRole('button', { name: `Place ${title} in book…` });
const shownTitles = () => [...document.querySelectorAll('.list-row__title')].map((title) => title.textContent);
const waitForTitles = (titles: string[]) => waitFor(() => expect(shownTitles()).toEqual(titles));
const keptNoteIds = () => vi.mocked(api.setNoteReferenceOnly).mock.calls.map(([noteId]) => noteId);

function keptAsReference(noteId: string): NoteDto {
  const note = notes.find((candidate) => candidate.id === noteId)!;
  return { ...note, metadata: { ...note.metadata, lifecycle: { ...note.metadata.lifecycle, reference_only: true } } };
}

/** A press by mouse or finger; jsdom focuses nothing by itself. */
function clickWithPointer(element: HTMLElement, clickCount = 1) {
  fireEvent.pointerDown(element);
  element.focus();
  fireEvent.click(element, { detail: clickCount });
}

function activateWithKeyboard(element: HTMLElement) {
  element.focus();
  fireEvent.keyDown(element, { key: 'Enter' });
  fireEvent.click(element, { detail: 0 });
}

const rowShiftGuardElapses = () => new Promise((resolve) => { setTimeout(resolve, ROW_SHIFT_CLICK_GUARD_MS); });

beforeEach(async () => {
  dropHeldListView();
  const storage = memoryLocalStorage();
  storage.setItem('syllepsis.listSort.notebox', JSON.stringify({ field: 'title', direction: 'asc' }));
  vi.stubGlobal('localStorage', storage);
  notes = TITLES.map((title) => noteboxNoteFixture({ id: title.toLowerCase(), title }));
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (visibility === 'active' ? notes : []));
  vi.mocked(api.getBookConfig).mockResolvedValue({ placement: { suggestion_batch_note_limit: 100 } } as BookConfig);
  vi.mocked(api.setNoteReferenceOnly).mockImplementation(async (noteId) => keptAsReference(noteId));
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo, editingNoteId: null, categories: [] });
  render(<UnsortedQueue />);
  await screen.findByText('Alpha');
  fireEvent.click(screen.getByRole('button', { name: /^Showing:/ }));
  fireEvent.click(screen.getByRole('menuitemradio', { name: /To place/ }));
  await waitForTitles(TITLES);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  useToastStore.getState().dismissAllToasts();
});

describe('a double click on Keep as reference', () => {
  it('writes once while the first write is still running', async () => {
    let finishWrite = () => {};
    vi.mocked(api.setNoteReferenceOnly).mockImplementation((noteId) => new Promise((resolve) => {
      finishWrite = () => resolve(keptAsReference(noteId));
    }));
    clickWithPointer(keepButton('Alpha'));
    clickWithPointer(keepButton('Alpha'), 2);
    await act(async () => finishWrite());

    await waitForTitles(['Beta', 'Gamma']);
    expect(keptNoteIds()).toEqual(['alpha']);
  });

  it('leaves the row that moved up alone, until the double-click time has passed', async () => {
    clickWithPointer(keepButton('Alpha'));
    await waitForTitles(['Beta', 'Gamma']);
    clickWithPointer(keepButton('Beta'), 2);
    expect(keptNoteIds()).toEqual(['alpha']);

    await rowShiftGuardElapses();
    clickWithPointer(keepButton('Beta'));
    await waitForTitles(['Gamma']);
    expect(keptNoteIds()).toEqual(['alpha', 'beta']);
  });

  it('can be tried again after a failed write', async () => {
    vi.mocked(api.setNoteReferenceOnly).mockRejectedValueOnce(new Error('disk full'));
    clickWithPointer(keepButton('Alpha'));
    await screen.findByText(/disk full/);
    fireEvent.click(keepButton('Alpha'));
    await waitForTitles(['Beta', 'Gamma']);
  });
});

describe('focus after a row leaves', () => {
  it('goes to the same control of the next row, then the previous one, then the heading', async () => {
    activateWithKeyboard(keepButton('Beta'));
    await waitForTitles(['Alpha', 'Gamma']);
    expect(document.activeElement).toBe(keepButton('Gamma'));

    await rowShiftGuardElapses();
    activateWithKeyboard(keepButton('Gamma'));
    await waitForTitles(['Alpha']);
    expect(document.activeElement).toBe(keepButton('Alpha'));

    await rowShiftGuardElapses();
    activateWithKeyboard(keepButton('Alpha'));
    await waitForTitles([]);
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: /Notebox/ }));
  });

  it('a held Enter does not work through the list', () => {
    const button = keepButton('Alpha');
    expect(fireEvent.keyDown(button, { key: 'Enter' })).toBe(true);
    expect(fireEvent.keyDown(button, { key: 'Enter', repeat: true })).toBe(false);
  });

  it('is not moved for a pointer user', async () => {
    clickWithPointer(keepButton('Alpha'));
    await waitForTitles(['Beta', 'Gamma']);
    expect(document.activeElement).toBe(document.body);
  });

  it('goes to the next Place button after placing', async () => {
    vi.mocked(requestPlaceInBook).mockResolvedValue({
      kind: 'placed', andNext: false, result: { note: { ...notes[0], sorted: true } },
    } as PlaceInBookOutcome);
    activateWithKeyboard(placeButton('Alpha'));
    await waitForTitles(['Beta', 'Gamma']);
    expect(document.activeElement).toBe(placeButton('Beta'));
  });

  it('waits for a dialog that outlives the row, such as Compare after its merge', async () => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    dialog.tabIndex = -1;
    document.body.append(dialog);
    activateWithKeyboard(keepButton('Alpha'));
    dialog.focus();
    await waitForTitles(['Beta', 'Gamma']);
    expect(document.activeElement).toBe(dialog);

    dialog.remove();
    // Closing a dialog renders the view it belongs to.
    act(() => useStore.setState({ categories: [] }));
    expect(document.activeElement).toBe(keepButton('Beta'));
  });

  it('stays put when a filter, not an action, takes the rows away', async () => {
    keepButton('Alpha').focus();
    fireEvent.keyDown(keepButton('Alpha'), { key: 'f' });
    fireEvent.click(screen.getByRole('button', { name: /^Showing:/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: /Recent/ }));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Keep as reference: Alpha' })).toBeNull());
    expect(document.activeElement?.closest('.notebox-row') ?? null).toBeNull();
  });
});
