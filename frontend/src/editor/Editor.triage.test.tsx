// The triage loop inside the full Editor: a note opened from a Notebox row walks that list with
// Previous/Next, skips notes that left it, ends when a note is opened any other way, and "Place
// and next" moves on without the outgoing note's trailing save undoing the placement.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import { EMPTY_READING_TRAIL } from '../lib/readingTrail';
import { endEditorNoteSequence, startEditorNoteSequence, useEditorNoteSequenceStore } from '../lib/editorNoteSequenceStore';
import { useToastStore } from '../lib/toastStore';
import { forgetAllCreationSnapshots, recordNewNoteCreationSnapshot } from '../lib/newNoteCreationSnapshots';
import { PlaceInBookDialogHost } from '../placement/PlaceInBookDialogHost';
import { usePlaceInBookDialogStore } from '../placement/placeInBookDialogStore';
import type { NoteDto, PriorEdge } from '../types';
import type { PlaceNoteResult, PlacementPreview, PlacementTargetNote } from '../types/placement';
import { deferred, installLocalStorageStub, unlockedNote } from './editorTestFixtures';

const KITCHEN_PRIOR: PriorEdge = { target: { note: 'n-kitchen' }, kind: 'new_paragraph' };
const TARGETS: PlacementTargetNote[] = [{ id: 'n-kitchen', title: 'Kitchen', chapter_path: ['House'], excerpt: '' }];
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
  placeNote: vi.fn<(id: string) => Promise<PlaceNoteResult>>(),
  requestDeletion: vi.fn<(id: string) => Promise<NoteDto>>(),
}));

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    listNoteTitles: vi.fn(async () => []),
    listNotes: vi.fn(async () => []),
    overlapCandidates: vi.fn(async () => []),
    relatedNotes: vi.fn(async () => []),
    noteEditingFinished: vi.fn(async () => {}),
    noteEmbeddingDetails: vi.fn(async () => null),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
    requestDeletion: mocks.requestDeletion,
  },
}));
vi.mock('../lib/placementApi', () => ({
  placementApi: {
    placementSuggestions: vi.fn(async () => []),
    placementTargets: vi.fn(async () => TARGETS),
    previewNotePlacement: vi.fn(async () => PREVIEW),
    placeNote: mocks.placeNote,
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

const LIST_ORDER = ['note-a', 'note-b', 'note-c', 'note-d'];
const TITLES: Record<string, string> = { 'note-a': 'Alder', 'note-b': 'Birch', 'note-c': 'Cedar', 'note-d': 'Dogwood' };

/** The notes on disk; saves and placements change them like the backend would. */
let storedNotes: Map<string, NoteDto>;

function storeNote(note: NoteDto) {
  storedNotes.set(note.id, note);
}

function withMarkedForDeletion(note: NoteDto): NoteDto {
  return { ...note, metadata: { ...note.metadata, lifecycle: { marked_for_deletion_at: '2026-12-12T00:00:00Z' } } };
}

/** Renders whatever note the app store says the editor shows, like Workspace does. */
function EditorForOpenNote() {
  const editingNoteId = useStore((state) => state.editingNoteId);
  const view = useStore((state) => state.view);
  const editingMode = useStore((state) => state.editingMode);
  return view === 'editor' && editingNoteId ? <Editor noteId={editingNoteId} initialMode={editingMode} /> : null;
}

/** What a Notebox row click does. */
function openFromNotebox(noteId: string) {
  act(() => {
    startEditorNoteSequence({
      origin: 'notebox',
      entries: LIST_ORDER.map((id) => ({ noteId: id, title: TITLES[id] })),
      openedNoteId: noteId,
      placedNotesLeaveList: true,
    });
    useStore.getState().openEditor(noteId);
  });
}

function nextButton() {
  return screen.getByRole('button', { name: 'Next note' }) as HTMLButtonElement;
}

function previousButton() {
  return screen.getByRole('button', { name: 'Previous note' }) as HTMLButtonElement;
}

async function waitForEditorOn(noteId: string) {
  await waitFor(() => expect(useStore.getState().editingNoteId).toBe(noteId));
  await screen.findByDisplayValue(TITLES[noteId]);
}

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  endEditorNoteSequence();
  forgetAllCreationSnapshots();
  useToastStore.getState().dismissAllToasts();
  storedNotes = new Map(LIST_ORDER.map((id) => [id, unlockedNote({ id, title: TITLES[id], body: `${TITLES[id]} body` })]));
  mocks.getNote.mockImplementation(async (id) => {
    const note = storedNotes.get(id);
    if (!note) throw new Error(`note not found: ${id}`);
    return note;
  });
  // Like core's update_note: the book position is kept from disk, never taken from the DTO.
  mocks.updateNote.mockImplementation(async (note) => {
    const onDisk = storedNotes.get(note.id)!;
    const saved = { ...note, prior: onDisk.prior, sorted: onDisk.sorted };
    storeNote(saved);
    return saved;
  });
  mocks.requestDeletion.mockImplementation(async (id) => {
    const trashed = withMarkedForDeletion(storedNotes.get(id)!);
    storeNote(trashed);
    return trashed;
  });
  useStore.setState({
    editorFocusMode: false,
    desktopSidebarCollapsed: false,
    sidebarOpen: false,
    pluginsLoaded: true,
    categories: [],
    view: 'unsorted',
    editingNoteId: null,
    readingTrail: EMPTY_READING_TRAIL,
    editorFocusBodyRequest: null,
  });
});

afterEach(() => {
  cleanup();
  usePlaceInBookDialogStore.getState().cancelAllPendingRequests();
});

describe('Previous/Next over the Notebox list', () => {
  it('walks the Notebox order, says so, skips a placed note, and Back returns to the Notebox', async () => {
    render(<EditorForOpenNote />);
    openFromNotebox('note-a');
    await waitForEditorOn('note-a');
    expect(previousButton().disabled).toBe(true);
    expect(previousButton().title).toBe('No previous note in Notebox');
    expect(nextButton().title).toBe('Next in Notebox: Birch');

    fireEvent.click(nextButton());
    await waitForEditorOn('note-b');
    expect(useStore.getState().editingMode).toBe('edit');
    expect(previousButton().title).toBe('Previous in Notebox: Alder');

    // Cedar was placed in the book meanwhile: it left the Not-in-book list.
    storeNote({ ...storedNotes.get('note-c')!, prior: KITCHEN_PRIOR, sorted: true });
    fireEvent.click(nextButton());
    await waitForEditorOn('note-d');
    expect(nextButton().disabled).toBe(true);
    expect(nextButton().title).toBe('No next note in Notebox');
    // The skipped note stays skipped on the way back.
    expect(previousButton().title).toBe('Previous in Notebox: Birch');
    fireEvent.click(previousButton());
    await waitForEditorOn('note-b');

    fireEvent.click(screen.getByRole('button', { name: 'Back to Notebox' }));
    await waitFor(() => expect(useStore.getState().view).toBe('unsorted'));
    expect(useEditorNoteSequenceStore.getState().sequence).toBeNull();
  });

  it('does not lead back to an untouched new note discarded on the way', async () => {
    // Birch was created this session and never touched.
    recordNewNoteCreationSnapshot(storedNotes.get('note-b')!);
    render(<EditorForOpenNote />);
    openFromNotebox('note-b');
    await waitForEditorOn('note-b');

    fireEvent.click(nextButton());
    await waitForEditorOn('note-c');
    expect(mocks.requestDeletion).toHaveBeenCalledWith('note-b');
    expect(previousButton().title).toBe('Previous in Notebox: Alder');
    fireEvent.click(previousButton());
    await waitForEditorOn('note-a');
  });

  it('skips a note that is in Trash', async () => {
    storeNote(withMarkedForDeletion(storedNotes.get('note-b')!));
    render(<EditorForOpenNote />);
    openFromNotebox('note-a');
    await waitForEditorOn('note-a');

    fireEvent.click(nextButton());
    await waitForEditorOn('note-c');
  });

  it('skips a note that cannot be loaded and says so', async () => {
    storedNotes.delete('note-b');
    render(<EditorForOpenNote />);
    openFromNotebox('note-a');
    await waitForEditorOn('note-a');

    fireEvent.click(nextButton());
    await waitForEditorOn('note-c');
    expect(useToastStore.getState().queuedToasts.map((toast) => toast.message))
      .toContain('Skipped "Birch" in Notebox: it could not be opened.');
  });

  it('ends when a note is opened any other way, and the book order takes over', async () => {
    storedNotes.set('note-elsewhere', unlockedNote({ id: 'note-elsewhere', title: 'Elsewhere', body: '' }));
    render(<EditorForOpenNote />);
    openFromNotebox('note-a');
    await waitForEditorOn('note-a');
    expect(nextButton().title).toBe('Next in Notebox: Birch');

    // e.g. a Search hit or a link.
    act(() => useStore.getState().openEditor('note-elsewhere', 'read'));
    await screen.findByDisplayValue('Elsewhere');
    expect(useEditorNoteSequenceStore.getState().sequence).toBeNull();
    expect(nextButton().title).toBe('No next note in book');
    expect(nextButton().disabled).toBe(true);
  });
});

describe('Place and next', () => {
  it('opens the next note in Edit mode and keeps the placement the outgoing note saved', async () => {
    const placement = deferred<PlaceNoteResult>();
    mocks.placeNote.mockReturnValue(placement.promise);
    render(<><EditorForOpenNote /><PlaceInBookDialogHost /></>);
    openFromNotebox('note-a');
    await waitForEditorOn('note-a');

    fireEvent.click(screen.getByRole('button', { name: /Details/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Place in book ?(Not in book|In book)$/ }));
    fireEvent.click(await screen.findByRole('button', { name: 'Place in book…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Place in book' });
    fireEvent.click((await within(dialog).findAllByRole('option', { name: /Kitchen/ }))[0]);
    const placeAndNext = within(dialog).getByRole('button', { name: 'Place and next' }) as HTMLButtonElement;
    await waitFor(() => expect(placeAndNext.disabled).toBe(false));
    fireEvent.click(placeAndNext);
    await waitFor(() => expect(mocks.placeNote).toHaveBeenCalledTimes(1));

    // Typed while the placement runs: the outgoing note's trailing save carries this title.
    fireEvent.change(screen.getByRole('textbox', { name: 'Note title' }), { target: { value: 'Alder, renamed' } });
    const placed: NoteDto = { ...storedNotes.get('note-a')!, prior: KITCHEN_PRIOR, sorted: true };
    storeNote(placed);
    placement.resolve({ note: placed, repositioned_note_ids: [], warnings: [] });

    await waitForEditorOn('note-b');
    expect(useStore.getState().editingMode).toBe('edit');
    const savesOfPlacedNote = mocks.updateNote.mock.calls.map(([note]) => note).filter((note) => note.id === 'note-a');
    expect(savesOfPlacedNote.at(-1)?.title).toBe('Alder, renamed');
    savesOfPlacedNote.forEach((note) => expect(note.prior).toEqual(KITCHEN_PRIOR));
    expect(storedNotes.get('note-a')?.prior).toEqual(KITCHEN_PRIOR);
    // The placed note left the list: Previous skips it.
    expect(previousButton().disabled).toBe(true);
  });
});
