// "New in …" from a category page, through the real editor and back: the note lands in the list
// once and marked, or the writer is told where it went. Untouched drafts are discarded.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from '../editor/Editor';
import { deferred, installLocalStorageStub, unlockedNote } from '../editor/editorTestFixtures';
import { forgetAllCategoryCaptures } from '../lib/categoryCaptures';
import { EMPTY_NOTE_DISCARDED_MESSAGE } from '../lib/discardUntouchedNewNote';
import { dropHeldListView } from '../lib/heldListViewStore';
import { forgetAllCreationSnapshots } from '../lib/newNoteCreationSnapshots';
import { EMPTY_READING_TRAIL } from '../lib/readingTrail';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import { CategoryView } from './CategoryView';
import type { CategoryListing, CreateNoteOptions, NoteDto } from '../types';

const mocks = vi.hoisted(() => ({
  createNote: vi.fn(),
  getNote: vi.fn(),
  updateNote: vi.fn(),
  requestDeletion: vi.fn(),
  listNotePreviews: vi.fn(),
}));

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 280,
  api: {
    ...mocks,
    categoryHiddenNoteCount: vi.fn(async () => 0),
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
vi.mock('../components/Icon', () => ({ Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span> }));
vi.mock('../editor/MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('../editor/LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('../editor/CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('../editor/DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('../editor/OverlapBanner', () => ({ OverlapBanner: () => null }));

// jsdom has no layout: Lexical scrolls a focused caret into view through Range geometry.
if (!('getBoundingClientRect' in Range.prototype)) {
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', { value: () => new DOMRect() });
}

const NEW_NOTE_ID = 'note-new';
const work: CategoryListing = { name: 'work', long_name: 'Work', heading_level: 2, hidden_in_lists: false };

let storedNotes: Map<string, NoteDto>;
let hidingCategories: string[];

function withHidingCategories(note: NoteDto): NoteDto {
  return { ...note, hidden_by_categories: note.categories.filter((name) => hidingCategories.includes(name)) };
}

function Workspace() {
  const { view, editingNoteId, editingMode } = useStore();
  if (view === 'editor' && editingNoteId) return <Editor noteId={editingNoteId} initialMode={editingMode} />;
  return view === 'category' ? <CategoryView /> : null;
}

async function startNoteInWork() {
  render(<Workspace />);
  const [newInWork] = await screen.findAllByRole('button', { name: 'New in Work' });
  fireEvent.click(newInWork);
  return (await screen.findByRole('textbox', { name: 'Note title' })) as HTMLInputElement;
}

async function goBack() {
  fireEvent.click(screen.getByRole('button', { name: /^Back/ }));
  await waitFor(() => expect(useStore.getState().view).toBe('category'));
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
}

function toastMessages() {
  return useToastStore.getState().queuedToasts.map((toast) => toast.message);
}

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  forgetAllCreationSnapshots();
  forgetAllCategoryCaptures();
  dropHeldListView();
  useToastStore.getState().dismissAllToasts();
  hidingCategories = [];
  storedNotes = new Map([['note-old', unlockedNote({ id: 'note-old', title: 'Old', categories: ['work'] })]]);
  mocks.createNote.mockImplementation(async (_type, _title, _inherit, options?: CreateNoteOptions) => {
    const created = withHidingCategories(unlockedNote({
      id: NEW_NOTE_ID, title: '', summary: '', body: '', sorted: false, categories: options?.categories ?? [],
    }));
    storedNotes.set(created.id, created);
    return created;
  });
  mocks.getNote.mockImplementation(async (id: string) => storedNotes.get(id)!);
  mocks.updateNote.mockImplementation(async (note: NoteDto) => {
    const saved = withHidingCategories(note);
    storedNotes.set(note.id, saved);
    return saved;
  });
  mocks.requestDeletion.mockImplementation(async (id: string) => {
    const note = storedNotes.get(id)!;
    const trashed = { ...note, metadata: { ...note.metadata, lifecycle: { marked_for_deletion_at: '2026-12-15T00:00:00Z' } } };
    storedNotes.set(id, trashed);
    return trashed;
  });
  mocks.listNotePreviews.mockImplementation(async () => [...storedNotes.values()].filter((note) => (
    !note.hidden_by_categories?.length && !note.metadata.lifecycle?.marked_for_deletion_at
  )));
  useStore.setState({
    book: { name: 'A', path: '/books/a', book_id: 'book-1', open_warning: null },
    categories: [work], activeCategory: 'work', view: 'category', editingNoteId: null,
    editorFocusMode: false, pluginsLoaded: true, readingTrail: EMPTY_READING_TRAIL, editorFocusBodyRequest: null,
  });
});

describe('New in a category', () => {
  it('lists the saved note once, marked, when the writer goes back', async () => {
    const title = await startNoteInWork();
    const categoryLine = screen.getByRole('group', { name: 'Note categories' });
    expect(within(categoryLine).getByText('#work')).toBeTruthy();
    fireEvent.change(title, { target: { value: 'Fresh thought' } });
    await goBack();

    expect(screen.getAllByText('Fresh thought')).toHaveLength(1);
    expect(document.querySelector('.cv-row--just-captured')?.textContent).toContain('Fresh thought');
    expect(screen.getByText('Old')).toBeTruthy();
    expect(toastMessages()).toEqual([]);
  });

  it('says where the note went when its category was removed, and lets it be put back', async () => {
    const title = await startNoteInWork();
    fireEvent.change(title, { target: { value: 'Elsewhere' } });
    fireEvent.click(screen.getByRole('button', { name: 'Remove #work from this note' }));
    expect(screen.getByText(/Not in #work\. This note will be in the Notebox, under To place/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Add back #work' }));
    fireEvent.click(screen.getByRole('button', { name: 'Remove #work from this note' }));
    await goBack();

    expect(screen.queryByText('Elsewhere')).toBeNull();
    expect(storedNotes.get(NEW_NOTE_ID)?.categories).toEqual([]);
    expect(toastMessages()).toEqual(['Saved without #work. The note is in the Notebox, under To place.']);
  });

  it('keeps a note whose only edit was removing the category', async () => {
    await startNoteInWork();
    fireEvent.click(screen.getByRole('button', { name: 'Remove #work from this note' }));
    await goBack();

    expect(mocks.requestDeletion).not.toHaveBeenCalled();
    expect(toastMessages()).toEqual(['Saved without #work. The note is in the Notebox, under To place.']);
  });

  it('discards an untouched draft: its category alone is not an edit', async () => {
    await startNoteInWork();
    await goBack();

    expect(mocks.requestDeletion).toHaveBeenCalledWith(NEW_NOTE_ID);
    expect(toastMessages()).toEqual([EMPTY_NOTE_DISCARDED_MESSAGE]);
    expect(document.querySelectorAll('.cv-row')).toHaveLength(1);
  });

  it('explains a category that hides its notes, before and after', async () => {
    hidingCategories = ['work'];
    storedNotes.clear();
    useStore.setState({ categories: [{ ...work, hide_tagged_notes: true }] });
    const title = await startNoteInWork();
    expect(screen.getByText('Hidden by category #work')).toBeTruthy();
    fireEvent.change(title, { target: { value: 'Secret' } });
    await goBack();

    expect(screen.getByText(/a new note here is saved but not listed/)).toBeTruthy();
    expect(screen.queryByText('Secret')).toBeNull();
    expect(toastMessages()).toEqual([
      'Saved, but #work hides its notes from lists. The note is in the Notebox, with Include private on in Filters.',
    ]);
  });

  it('a failed create shows an error and stays on the category', async () => {
    mocks.createNote.mockRejectedValue('there is no category #work in this book, so the note was not created');
    render(<Workspace />);
    fireEvent.click((await screen.findAllByRole('button', { name: 'New in Work' }))[0]);
    await waitFor(() => expect(toastMessages()).toHaveLength(1));
    expect(toastMessages()[0]).toMatch(/^Could not create the note/);
    expect(useStore.getState().view).toBe('category');
  });

  it('a failed save keeps the writer on the draft with the text', async () => {
    const title = await startNoteInWork();
    mocks.updateNote.mockRejectedValue(new Error('disk full'));
    fireEvent.change(title, { target: { value: 'Not lost' } });
    fireEvent.click(screen.getByRole('button', { name: /^Back/ }));
    await screen.findByText(/disk full/);
    expect(useStore.getState().view).toBe('editor');
    expect(title.value).toBe('Not lost');
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
  });

  it('opened afresh later, the page neither marks nor reports an old capture', async () => {
    const title = await startNoteInWork();
    fireEvent.change(title, { target: { value: 'Earlier' } });
    fireEvent.click(screen.getByRole('button', { name: 'Remove #work from this note' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalled());
    act(() => useStore.getState().setView('search'));
    // What the workspace does on a move to a view other than the editor or the held one.
    dropHeldListView();
    act(() => useStore.getState().setView('category'));
    await screen.findByText('Old');
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(toastMessages()).toEqual([]);
    expect(document.querySelector('.cv-row--just-captured')).toBeNull();
  });

  it('removing the category during a save sticks, on screen and in the next save', async () => {
    const title = await startNoteInWork();
    const heldSave = deferred<NoteDto>();
    mocks.updateNote.mockReturnValueOnce(heldSave.promise);
    fireEvent.change(title, { target: { value: 'Moved mid-save' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole('button', { name: 'Remove #work from this note' }));
    await act(async () => { heldSave.resolve(mocks.updateNote.mock.calls[0][0]); });

    expect(screen.queryByRole('button', { name: 'Remove #work from this note' })).toBeNull();
    await goBack();
    expect(storedNotes.get(NEW_NOTE_ID)?.categories).toEqual([]);
    expect(toastMessages()).toEqual(['Saved without #work. The note is in the Notebox, under To place.']);
  });

  it('announces the destination through a region that is there from the start', async () => {
    await startNoteInWork();
    const region = within(screen.getByRole('group', { name: 'Note categories' })).getByRole('status');
    expect(region.textContent).toBe('');
    fireEvent.click(screen.getByRole('button', { name: 'Remove #work from this note' }));
    expect(region.isConnected).toBe(true);
    expect(region.textContent).toMatch(/^Not in #work\./);
    // Voice control matches on the visible words.
    const addBack = screen.getByRole('button', { name: 'Add back #work' });
    expect(addBack.getAttribute('aria-label')).toContain(addBack.textContent);
  });

  /** Back from a draft saved without its category, with the read that explains it held. */
  async function returnWithHeldRead() {
    const title = await startNoteInWork();
    fireEvent.change(title, { target: { value: 'Elsewhere' } });
    fireEvent.click(screen.getByRole('button', { name: 'Remove #work from this note' }));
    const heldRead = deferred<NoteDto>();
    mocks.getNote.mockReturnValue(heldRead.promise);
    fireEvent.click(screen.getByRole('button', { name: /^Back/ }));
    await waitFor(() => expect(useStore.getState().view).toBe('category'));
    return () => act(async () => { heldRead.resolve(storedNotes.get(NEW_NOTE_ID)!); });
  }

  it('still says where the note went when the writer has moved to another page', async () => {
    const answerRead = await returnWithHeldRead();
    act(() => useStore.getState().setView('search'));
    await answerRead();
    expect(toastMessages()).toEqual(['Saved without #work. The note is in the Notebox, under To place.']);
  });

  it('says nothing in another book, or once the note is open again', async () => {
    const answerRead = await returnWithHeldRead();
    act(() => {
      useStore.getState().setView('search');
      useStore.setState({ book: { name: 'B', path: '/books/b', book_id: 'book-2', open_warning: null } });
    });
    await answerRead();
    expect(toastMessages()).toEqual([]);

    cleanup();
    useStore.setState({ book: { name: 'A', path: '/books/a', book_id: 'book-1', open_warning: null }, view: 'category' });
    mocks.getNote.mockImplementation(async (id: string) => storedNotes.get(id)!);
    const answerSecondRead = await returnWithHeldRead();
    act(() => useStore.setState({ view: 'editor', editingNoteId: NEW_NOTE_ID, editingMode: 'edit' }));
    await answerSecondRead();
    expect(toastMessages()).toEqual([]);
  });

  it('never lists an untouched draft whose discard is still running', async () => {
    await startNoteInWork();
    const heldDeletion = deferred<void>();
    const trash = mocks.requestDeletion.getMockImplementation()!;
    mocks.requestDeletion.mockImplementation(async (id: string) => { await heldDeletion.promise; return trash(id); });
    // Back waits for the discard; meanwhile the writer clicks the category in the sidebar.
    fireEvent.click(screen.getByRole('button', { name: /^Back/ }));
    await waitFor(() => expect(mocks.requestDeletion).toHaveBeenCalled());
    act(() => useStore.getState().setView('category'));
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(document.querySelectorAll('.cv-row')).toHaveLength(1);

    await act(async () => { heldDeletion.resolve(); });
    await waitFor(() => expect(toastMessages()).toEqual([EMPTY_NOTE_DISCARDED_MESSAGE]));
    expect(document.querySelectorAll('.cv-row')).toHaveLength(1);
    expect(document.querySelector('.cv-row--just-captured')).toBeNull();
  });
});
