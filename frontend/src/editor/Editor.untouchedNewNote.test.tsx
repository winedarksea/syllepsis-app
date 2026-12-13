// Untouched-new-note cleanup inside the full Editor: a note created this session and left exactly
// as created goes to Trash (with Undo) when the writer leaves it; anything typed, ever saved or
// still saving keeps it.
import { StrictMode } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import { EMPTY_READING_TRAIL } from '../lib/readingTrail';
import { createNoteAndOpenEditor } from '../lib/createNoteAndOpenEditor';
import { forgetAllCreationSnapshots } from '../lib/newNoteCreationSnapshots';
import { EMPTY_NOTE_DISCARDED_MESSAGE } from '../lib/discardUntouchedNewNote';
import { useToastStore } from '../lib/toastStore';
import type { NoteDto, RestoredNote } from '../types';
import { deferred, installLocalStorageStub, unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  createNote: vi.fn<() => Promise<NoteDto>>(),
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  requestDeletion: vi.fn<(id: string) => Promise<NoteDto>>(),
  restoreNote: vi.fn<(id: string) => Promise<RestoredNote>>(),
  saveTableData: vi.fn<() => Promise<string>>(),
}));

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../lib/api', () => ({
  api: {
    createNote: mocks.createNote,
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    requestDeletion: mocks.requestDeletion,
    restoreNote: mocks.restoreNote,
    saveTableData: mocks.saveTableData,
    readTableData: vi.fn(async () => ({ rows: [['new cell', '']], csv_revision: 'revision-created' })),
    sidebarSummary: vi.fn(() => new Promise(() => {})),
    listNoteTitles: vi.fn(async () => []),
    listNotes: vi.fn(async () => []),
    noteEditingFinished: vi.fn(async () => {}),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
  },
}));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));
vi.mock('./MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

// jsdom has no layout: Lexical scrolls a focused caret into view through Range geometry.
if (!('getBoundingClientRect' in Range.prototype)) {
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', { value: () => new DOMRect() });
}

const NEW_NOTE_ID = 'note-new-01j00000000000000000000000';
const OTHER_NOTE = unlockedNote({ id: 'note-other', title: 'Other', body: 'other body' });

let storedNotes: Map<string, NoteDto>;
let viewWhenTrashed: string | null;

function EditorForOpenNote() {
  const editingNoteId = useStore((state) => state.editingNoteId);
  const view = useStore((state) => state.view);
  const editingMode = useStore((state) => state.editingMode);
  return view === 'editor' && editingNoteId ? <Editor noteId={editingNoteId} initialMode={editingMode} /> : null;
}

async function createAndOpenNewNote() {
  render(<EditorForOpenNote />);
  await act(async () => { await createNoteAndOpenEditor(); });
  return (await screen.findByRole('textbox', { name: 'Note title' })) as HTMLInputElement;
}

function pressBack() {
  fireEvent.click(screen.getByRole('button', { name: 'Back to Notebox' }));
}

function toastMessages() {
  return useToastStore.getState().queuedToasts.map((toast) => toast.message);
}

/** Lets every pending promise chain (reads, the trash write) settle. */
async function settle() {
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
}

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  forgetAllCreationSnapshots();
  useToastStore.getState().dismissAllToasts();
  const created = unlockedNote({ id: NEW_NOTE_ID, title: '', summary: '', body: '' });
  storedNotes = new Map([[created.id, created], [OTHER_NOTE.id, OTHER_NOTE]]);
  mocks.createNote.mockImplementation(async () => created);
  mocks.getNote.mockImplementation(async (id) => {
    const note = storedNotes.get(id);
    if (!note) throw new Error(`note not found: ${id}`);
    return note;
  });
  mocks.updateNote.mockImplementation(async (note) => {
    const saved = { ...note, metadata: { ...note.metadata, dates: { ...note.metadata.dates, updated: '2026-12-12T10:00:00Z' } } };
    storedNotes.set(note.id, saved);
    return saved;
  });
  viewWhenTrashed = null;
  mocks.requestDeletion.mockImplementation(async (id) => {
    viewWhenTrashed = useStore.getState().view;
    return storedNotes.get(id)!;
  });
  mocks.restoreNote.mockImplementation(async (id) => ({ ...storedNotes.get(id)!, restore_notice: null }));
  useStore.setState({
    editorFocusMode: false,
    desktopSidebarCollapsed: false,
    sidebarOpen: false,
    pluginsLoaded: true,
    view: 'unsorted',
    editingNoteId: null,
    readingTrail: EMPTY_READING_TRAIL,
    editorFocusBodyRequest: null,
  });
});

describe('Untouched new note cleanup', () => {
  it('moves an untouched new note to Trash on Back, with an Undo that restores it', async () => {
    await createAndOpenNewNote();
    pressBack();

    await waitFor(() => expect(useStore.getState().view).toBe('unsorted'));
    expect(mocks.requestDeletion).toHaveBeenCalledWith(NEW_NOTE_ID);
    // Trashed before the Notebox shows, so the list it returns to never shows the note.
    expect(viewWhenTrashed).toBe('editor');
    const toast = useToastStore.getState().queuedToasts.find((queued) => queued.message === EMPTY_NOTE_DISCARDED_MESSAGE);
    expect(toast?.action?.label).toBe('Undo');

    act(() => toast!.action!.onAction());
    await waitFor(() => expect(mocks.restoreNote).toHaveBeenCalledWith(NEW_NOTE_ID));
  });

  it('does not discard the note the editor still shows (StrictMode re-mount)', async () => {
    render(<StrictMode><EditorForOpenNote /></StrictMode>);
    await act(async () => { await createNoteAndOpenEditor(); });
    await screen.findByRole('textbox', { name: 'Note title' });
    await settle();
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
  });

  it('moves an untouched new note to Trash when another note is opened', async () => {
    await createAndOpenNewNote();
    act(() => useStore.getState().openEditor(OTHER_NOTE.id, 'read'));
    await screen.findByDisplayValue('Other');

    await waitFor(() => expect(mocks.requestDeletion).toHaveBeenCalledWith(NEW_NOTE_ID));
    expect(toastMessages()).toContain(EMPTY_NOTE_DISCARDED_MESSAGE);
  });

  it('keeps a new note with typed text', async () => {
    const titleField = await createAndOpenNewNote();
    fireEvent.change(titleField, { target: { value: 'A real thought' } });
    pressBack();

    await waitFor(() => expect(useStore.getState().view).toBe('unsorted'));
    await settle();
    expect(mocks.updateNote).toHaveBeenCalledTimes(1);
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
    expect(toastMessages()).not.toContain(EMPTY_NOTE_DISCARDED_MESSAGE);
  });

  it('keeps a new note that was saved with text and then emptied again', async () => {
    const titleField = await createAndOpenNewNote();
    fireEvent.change(titleField, { target: { value: 'Second thoughts' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    fireEvent.change(titleField, { target: { value: '' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(2));
    pressBack();

    await waitFor(() => expect(useStore.getState().view).toBe('unsorted'));
    await settle();
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
  });

  it('keeps a new note whose save is still pending when the writer leaves, even if that save fails', async () => {
    const titleField = await createAndOpenNewNote();
    const pendingSave = deferred<NoteDto>();
    mocks.updateNote.mockReturnValue(pendingSave.promise);
    fireEvent.change(titleField, { target: { value: 'typed just before leaving' } });
    // Leaving for another view unmounts the editor while its final save is in flight.
    act(() => useStore.getState().setView('search'));
    await settle();
    expect(mocks.requestDeletion).not.toHaveBeenCalled();

    // Nothing reached disk, so the stored note still equals the creation snapshot: still kept.
    await act(async () => { pendingSave.reject(new Error('disk full')); });
    await settle();
    act(() => useStore.getState().openEditor(NEW_NOTE_ID));
    await screen.findByRole('textbox', { name: 'Note title' });
    act(() => useStore.getState().openEditor(OTHER_NOTE.id, 'read'));
    await screen.findByDisplayValue('Other');
    await settle();
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
  });

  it('keeps a note that changed on disk since it was created', async () => {
    await createAndOpenNewNote();
    const onDisk = storedNotes.get(NEW_NOTE_ID)!;
    storedNotes.set(NEW_NOTE_ID, { ...onDisk, metadata: { ...onDisk.metadata, lifecycle: { lock: 'unlock_delay' } } });
    pressBack();

    await waitFor(() => expect(useStore.getState().view).toBe('unsorted'));
    await settle();
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
  });

  it('keeps a new table whose cells were saved: its content is not in the body', async () => {
    const createdTable = unlockedNote({ id: 'note-new-table', type: 'table', title: '', summary: '', body: '' });
    storedNotes.set(createdTable.id, createdTable);
    mocks.createNote.mockImplementation(async () => createdTable);
    mocks.saveTableData.mockResolvedValue('revision-after-save');
    // Worst case for the check: saving cells leaves the note record itself as created.
    mocks.updateNote.mockImplementation(async () => createdTable);
    render(<EditorForOpenNote />);
    await act(async () => { await createNoteAndOpenEditor('table'); });
    fireEvent.change(await screen.findByDisplayValue('new cell'), { target: { value: 'filled in' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalled());
    pressBack();

    await waitFor(() => expect(useStore.getState().view).toBe('unsorted'));
    await settle();
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
  });
});
