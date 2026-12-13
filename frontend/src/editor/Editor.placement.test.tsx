// "Place in book" from the editor's property strip, inside the full Editor with the real dialog: nothing
// is written until the writer confirms, and a placement cannot be undone by (nor lose) text the
// editor saves around it.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import { PlaceInBookDialogHost } from '../placement/PlaceInBookDialogHost';
import { usePlaceInBookDialogStore } from '../placement/placeInBookDialogStore';
import type { NoteDto, NoteTitleEntry, PriorEdge } from '../types';
import type { NoteRemoval, PlaceNoteResult, PlacementPreview, PlacementTargetNote } from '../types/placement';
import { deferred, installLocalStorageStub, unlockedNote, unsavedChangesIndicator } from './editorTestFixtures';

const NOTE_ID = 'note-placed';
const KITCHEN_PRIOR: PriorEdge = { target: { note: 'n-kitchen' }, kind: 'new_paragraph' };
const TARGETS: PlacementTargetNote[] = [
  { id: 'n-hall', title: 'Hallway', chapter_path: ['House'], excerpt: '' },
  { id: 'n-kitchen', title: 'Kitchen', chapter_path: ['House'], excerpt: '' },
];
const NOTE_TITLES: NoteTitleEntry[] = TARGETS.map((target) => ({
  id: target.id, title: target.title, summary: '', body_first_line: '', prior: null, classification_kind: 'note',
}));
const PREVIEW: PlacementPreview = {
  previous: { id: 'n-kitchen', title: 'Kitchen' },
  next: null,
  chapter_path: ['House'],
  newly_following: [],
  shown_in_book_view: true,
  refusal_reason: null,
};

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  listNoteTitles: vi.fn(),
  placeNote: vi.fn<() => Promise<PlaceNoteResult>>(),
  removeNoteFromBook: vi.fn<() => Promise<NoteRemoval>>(),
}));

vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    listNoteTitles: mocks.listNoteTitles,
    listNotes: vi.fn(async () => []),
    noteNeighbors: vi.fn(async () => ({ previous: null, next: null })),
    overlapCandidates: vi.fn(async () => []),
    relatedNotes: vi.fn(async () => []),
    noteEditingFinished: vi.fn(async () => {}),
    noteEmbeddingDetails: vi.fn(async () => null),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
    assetData: vi.fn(async () => null),
  },
}));
vi.mock('../lib/placementApi', () => ({
  placementApi: {
    placementSuggestions: vi.fn(async () => []),
    placementTargets: vi.fn(async () => TARGETS),
    previewNotePlacement: vi.fn(async () => PREVIEW),
    previewNoteRemoval: vi.fn(async () => ({
      leaving_book: [{ id: 'note-placed', title: 'Placed' }], reattached: [], hidden_reattached_note_count: 0, refusal_reason: null,
    })),
    placeNote: mocks.placeNote,
    removeNoteFromBook: mocks.removeNoteFromBook,
  },
}));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

/** The note on disk; saves and placements update it like the backend would. */
let storedNote: NoteDto;

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  storedNote = unlockedNote({ id: NOTE_ID, title: 'Placed', body: 'baseline body', categories: [] });
  // The strip reads the prior note by id for "after <title>"; any other id is the open note.
  mocks.getNote.mockImplementation(async (id: string) => {
    const target = TARGETS.find((candidate) => candidate.id === id);
    return target ? unlockedNote({ id: target.id, title: target.title }) : storedNote;
  });
  // Like core's update_note: the book position is kept from disk, never taken from the DTO.
  mocks.updateNote.mockImplementation(async (note) => {
    storedNote = { ...note, prior: storedNote.prior, sorted: storedNote.sorted };
    return storedNote;
  });
  mocks.listNoteTitles.mockResolvedValue(NOTE_TITLES);
  useStore.setState({
    editorFocusMode: false,
    desktopSidebarCollapsed: false,
    sidebarOpen: false,
    pluginsLoaded: true,
    closeEditor: vi.fn(),
    openEditor: vi.fn(),
    categories: [],
  });
});

afterEach(() => {
  cleanup();
  usePlaceInBookDialogStore.getState().cancelAllPendingRequests();
});

async function renderEditorWithDialogHost() {
  render(
    <>
      <Editor noteId={NOTE_ID} initialMode="source" />
      <PlaceInBookDialogHost />
    </>,
  );
  return (await screen.findByDisplayValue('baseline body')) as HTMLTextAreaElement;
}

async function openDialogWith(buttonName: string, dialogName: string) {
  fireEvent.click(await screen.findByRole('button', { name: buttonName }));
  return screen.findByRole('dialog', { name: dialogName });
}

/** A placed note's position is a menu (Move / Remove) in the property strip. */
async function openDialogFromPositionMenu(itemName: string, dialogName: string) {
  fireEvent.click(screen.getByRole('button', { name: /^Place in book:/ }));
  fireEvent.click(await screen.findByRole('menuitem', { name: itemName }));
  return screen.findByRole('dialog', { name: dialogName });
}

async function chooseKitchenAndPlace(dialog: HTMLElement) {
  fireEvent.click((await within(dialog).findAllByRole('option', { name: /Kitchen/ }))[0]);
  const placeButton = within(dialog).getByRole('button', { name: 'Place in book' }) as HTMLButtonElement;
  await waitFor(() => expect(placeButton.disabled).toBe(false));
  fireEvent.click(placeButton);
}

/** The strip's position text: where the note sits, or "Place…" outside the book. */
function positionSummary() {
  return screen.getByTestId('note-property-strip-position').textContent;
}
const NOT_IN_BOOK_POSITION_TEXT = 'Place…';

describe('Editor Place in book', () => {
  it('writes nothing and keeps the position when the dialog is cancelled after switching kinds', async () => {
    await renderEditorWithDialogHost();
    expect(positionSummary()).toBe(NOT_IN_BOOK_POSITION_TEXT);
    const dialog = await openDialogWith('Place in book…', 'Place in book');
    fireEvent.click((await within(dialog).findAllByRole('option', { name: /Hallway/ }))[0]);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Change location' }));
    fireEvent.change(within(dialog).getByLabelText('Place'), { target: { value: 'under_category' } });
    fireEvent.change(within(dialog).getByLabelText('Place'), { target: { value: 'after_note' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));

    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(mocks.placeNote).not.toHaveBeenCalled();
    expect(mocks.removeNoteFromBook).not.toHaveBeenCalled();
    expect(mocks.updateNote).not.toHaveBeenCalled();
    expect(positionSummary()).toBe(NOT_IN_BOOK_POSITION_TEXT);
  });

  it('keeps text typed while a placement is in flight and the new position it saved', async () => {
    const textarea = await renderEditorWithDialogHost();
    fireEvent.change(textarea, { target: { value: 'typed before placing' } });
    const placement = deferred<PlaceNoteResult>();
    mocks.placeNote.mockReturnValue(placement.promise);

    const dialog = await openDialogWith('Place in book…', 'Place in book');
    await chooseKitchenAndPlace(dialog);

    // The draft is saved before the placement write.
    await waitFor(() => expect(mocks.placeNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote).toHaveBeenCalledTimes(1);
    expect(mocks.updateNote.mock.calls[0][0].body).toBe('typed before placing');

    // Typing and a save request while the placement runs: the save waits for the queue release.
    fireEvent.change(textarea, { target: { value: 'typed while placing' } });
    act(() => { window.dispatchEvent(new Event('blur')); });
    await act(async () => {});
    expect(mocks.updateNote).toHaveBeenCalledTimes(1);

    const placedNote: NoteDto = {
      ...storedNote, body: 'server copy', prior: KITCHEN_PRIOR, sorted: true, categories: ['house'],
      metadata: { ...storedNote.metadata, dates: { ...storedNote.metadata.dates, updated: '2026-12-12T00:00:00Z' } },
    };
    storedNote = placedNote;
    // Outside act: the trailing save starts on release, in a microtask, before React re-renders,
    // so it must read the placement from the editor's live note ref, not a later render.
    placement.resolve({ note: placedNote, repositioned_note_ids: [], warnings: [] });

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(2));
    const trailingSave = mocks.updateNote.mock.calls[1][0];
    expect(trailingSave.body).toBe('typed while placing');
    // The trailing save carries the placement as applied, so the draft never disagrees with disk.
    expect(trailingSave.prior).toEqual(KITCHEN_PRIOR);
    expect(trailingSave.categories).toEqual(['house']);
    expect(trailingSave.metadata.dates.updated).toBe('2026-12-12T00:00:00Z');
    expect(storedNote.prior).toEqual(KITCHEN_PRIOR);
    expect(textarea.value).toBe('typed while placing');
    await waitFor(() => expect(positionSummary()).toBe('In book · after Kitchen'));
    expect(screen.getByRole('button', { name: 'Place in book: In book · after Kitchen' })).toBeTruthy();
    // Opening a placed note reads only its prior note, never the whole-book title list.
    expect(mocks.listNoteTitles).not.toHaveBeenCalled();
  });

  it('removes the note from the book from the property strip', async () => {
    storedNote = { ...storedNote, prior: KITCHEN_PRIOR, sorted: true };
    mocks.removeNoteFromBook.mockImplementation(async () => {
      storedNote = { ...storedNote, prior: null, sorted: false };
      return { saved_note_ids: [NOTE_ID], removed_note_ids: [NOTE_ID], warnings: [] };
    });
    await renderEditorWithDialogHost();
    await waitFor(() => expect(positionSummary()).toBe('In book · after Kitchen'));

    const dialog = await openDialogFromPositionMenu('Remove from book…', 'Remove from book');
    const removeButton = within(dialog).getByRole('button', { name: 'Remove from book' }) as HTMLButtonElement;
    await waitFor(() => expect(removeButton.disabled).toBe(false));
    fireEvent.click(removeButton);

    await waitFor(() => expect(mocks.removeNoteFromBook).toHaveBeenCalledWith(NOTE_ID, 'only_this_note'));
    await waitFor(() => expect(positionSummary()).toBe(NOT_IN_BOOK_POSITION_TEXT));
    expect(screen.getByRole('button', { name: 'Place in book…' })).toBeTruthy();
    expect(mocks.placeNote).not.toHaveBeenCalled();
  });
});

describe('Editor placement keeps draft-only categories', () => {
  it('keeps a category added to the draft during the hold, in the note and the trailing save', async () => {
    useStore.setState({ categories: [{ name: 'garden', long_name: 'Garden' }] as never });
    await renderEditorWithDialogHost();
    const placement = deferred<PlaceNoteResult>();
    mocks.placeNote.mockReturnValue(placement.promise);
    fireEvent.click(screen.getByRole('button', { name: /Details/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Categories/ }));
    const dialog = await openDialogWith('Place in book…', 'Place in book');
    await chooseKitchenAndPlace(dialog);
    await waitFor(() => expect(mocks.placeNote).toHaveBeenCalledTimes(1));

    // The dialog is modal in the app; the editor must not rely on that to keep this edit.
    const combobox = screen.getByRole('combobox', { name: 'Add category' });
    fireEvent.change(combobox, { target: { value: 'pantry' } });
    fireEvent.click(screen.getByRole('option', { name: 'Create "pantry"' }));
    act(() => { window.dispatchEvent(new Event('blur')); });
    await act(async () => {});
    expect(mocks.updateNote).not.toHaveBeenCalled();

    const placedNote: NoteDto = { ...storedNote, prior: KITCHEN_PRIOR, sorted: true, categories: ['house'] };
    storedNote = placedNote;
    placement.resolve({ note: placedNote, repositioned_note_ids: [], warnings: [] });

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[0][0].categories).toEqual(['house', 'pantry']);
    expect(mocks.updateNote.mock.calls[0][0].prior).toEqual(KITCHEN_PRIOR);
  });
});

describe('Editor category combobox', () => {
  it('adds a category only on an explicit choice, then saves it with the note', async () => {
    useStore.setState({ categories: [{ name: 'garden', long_name: 'Garden' }] as never });
    await renderEditorWithDialogHost();
    fireEvent.click(screen.getByRole('button', { name: /Details/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Categories/ }));
    const combobox = screen.getByRole('combobox', { name: 'Add category' });

    fireEvent.change(combobox, { target: { value: 'kitch' } });
    fireEvent.keyDown(combobox, { key: 'Tab' });
    fireEvent.blur(combobox);
    expect(unsavedChangesIndicator()).toBeNull();

    fireEvent.change(combobox, { target: { value: 'kitchen' } });
    fireEvent.click(screen.getByRole('option', { name: 'Create "kitchen"' }));
    expect(unsavedChangesIndicator()).not.toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[0][0].categories).toEqual(['kitchen']);
  });
});
