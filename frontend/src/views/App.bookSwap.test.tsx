// Swapping the open book must start the workspace from a clean slate: per-book component state
// (load-issues banner, Sidebar sync provider, LLM job tray) remounts, and per-book store state
// (active world, open note, PIN status) is cleared. Lives under views/ because the vitest glob
// only reaches one directory below src/.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useEffect, useImperativeHandle, type ComponentProps } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../App';
import { useStore } from '../lib/store';
import { usePinLockStore } from '../lib/pinLock';
import type { BookInfo, MassDeletionRefusal, NoteLoadIssue, PinLockStatus } from '../types';
import { deferred } from '../editor/editorTestFixtures';
import type { Editor } from '../editor/Editor';
import type { Sidebar } from '../components/Sidebar';
import { createSerializedSaver } from '../editor/serializedSave';
import { openNoteInOtherBook } from '../lib/openNoteInOtherBook';
import { createChecklistTickQueue } from './tasks/checklistTickQueue';

const dialogMocks = vi.hoisted(() => ({ openDialog: vi.fn(), saveDialog: vi.fn(), ask: vi.fn() }));
const mountCounts = vi.hoisted(() => ({ sidebar: 0, llmJobTray: 0 }));
const editorMocks = vi.hoisted(() => ({ saveBeforeSwitch: vi.fn<() => Promise<boolean>>() }));
const apiMocks = vi.hoisted(() => ({
  // Desktop: the user picks a folder.
  platformBooksFolder: vi.fn(() => Promise.resolve(null)),
  getPinLockStatus: vi.fn(),
  allCategories: vi.fn(),
  unsortedNotes: vi.fn(),
  sidebarSummary: vi.fn(),
  listPlugins: vi.fn(),
  noteLoadIssues: vi.fn(),
  listTrackedBooks: vi.fn(),
  openBook: vi.fn(),
  cloudSyncProviderDescriptors: vi.fn(),
  cloudSyncProviderStatuses: vi.fn(),
  listCloudBooks: vi.fn(),
  openCloudBook: vi.fn(),
  previewPack: vi.fn(),
  importPackAsBook: vi.fn(),
  pendingMassDeletionRefusals: vi.fn(),
  noteChecklist: vi.fn(),
  setChecklistItemChecked: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: dialogMocks.openDialog,
  save: dialogMocks.saveDialog,
  ask: dialogMocks.ask,
}));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
vi.mock('../lib/updater', () => ({
  checkForUpdateOnStartup: vi.fn(() => Promise.resolve(null)),
  installUpdate: vi.fn(),
}));
vi.mock('../lib/api', () => ({ api: apiMocks }));
vi.mock('../components/Icon', () => ({ Icon: () => null }));

// Stand-ins that count mounts: a remount is what drops their per-book local state.
vi.mock('../components/Sidebar', () => ({
  Sidebar: ({ onSwitchBook, switchingBook }: ComponentProps<typeof Sidebar>) => {
    useEffect(() => {
      mountCounts.sidebar += 1;
    }, []);
    return <nav aria-label="sidebar stub"><button onClick={onSwitchBook} disabled={switchingBook}>Switch book</button></nav>;
  },
}));
vi.mock('../components/LlmJobTray', () => ({
  LlmJobTray: () => {
    useEffect(() => {
      mountCounts.llmJobTray += 1;
    }, []);
    return null;
  },
}));
vi.mock('../components/UnlockPinModal', () => ({ UnlockPinModal: () => null }));
vi.mock('../editor/Editor', () => ({
  Editor: ({ bookSwitchRef }: ComponentProps<typeof Editor>) => {
    useImperativeHandle(bookSwitchRef, () => ({ saveBeforeSwitch: editorMocks.saveBeforeSwitch }), []);
    return <p>Editor for book A</p>;
  },
}));
vi.mock('./BookView', () => ({ BookView: () => null }));
vi.mock('./UnsortedQueue', () => ({ UnsortedQueue: () => <div>unsorted stub</div> }));
vi.mock('./CategoryView', () => ({ CategoryView: () => null }));
vi.mock('./SearchView', () => ({ SearchView: () => null }));
vi.mock('./GraphView', () => ({ GraphView: () => null }));
vi.mock('./WorldView', () => ({ WorldView: () => null }));
vi.mock('./PrivacyView', () => ({ PrivacyView: () => null }));
vi.mock('./TrashView', () => ({ TrashView: () => null }));
vi.mock('./text-import/TextImportView', () => ({ TextImportView: () => null }));
vi.mock('./Diagnostics', () => ({ Diagnostics: () => null }));
vi.mock('./tasks/TasksView', () => ({ TasksView: () => null }));
vi.mock('./StatsView', () => ({ StatsView: () => null }));
vi.mock('./StyleCardsView', () => ({ StyleCardsView: () => null }));
vi.mock('./SettingsView', () => ({ SettingsView: () => null }));

// jsdom has no matchMedia; App reads it for the system theme and the desktop sidebar shell.
window.matchMedia = vi.fn().mockImplementation((query: string) => ({
  matches: false,
  media: query,
  addEventListener: vi.fn(),
  removeEventListener: vi.fn(),
})) as unknown as typeof window.matchMedia;

const bookA: BookInfo ={ name: 'Book A', path: '/books/a', book_id: 'book-1', open_warning: null };
const bookB: BookInfo = { name: 'Book B', path: '/books/b', book_id: 'book-2', open_warning: null };

function pinStatus(hint: string): PinLockStatus {
  return { configured: true, hint, unlocked: false, idle_relock_minutes: 5, remembered_key_available: false, notes_recovered_from_stale_base: [] };
}

function loadIssue(path: string): NoteLoadIssue {
  return { path, ulid: null, error: 'bad frontmatter' };
}

// The backend answers for whichever book is open; mirror that so stale renders are detectable.
let backendOpenBookPath = bookA.path;
const loadIssuesByBookPath: Record<string, NoteLoadIssue[]> = {
  [bookA.path]: [loadIssue('a/broken.md')],
  [bookB.path]: [loadIssue('b/broken.md')],
};

// Pending mass-deletion refusals the backend holds, per book path (open-time refusals included).
let pendingRefusalsByBookPath: Record<string, MassDeletionRefusal[]> = {};

function refusalRecordedWhileOpeningBookB(): MassDeletionRefusal {
  return {
    book_id: bookB.book_id,
    provider: 'drive',
    resolved_remote_root: '/Syllepsis/Book B',
    refused_directions: [{ direction: 'local', reason: 'opposite_side_empty' }],
    local_deletion_paths: ['one.md', 'two.md'],
    remote_deletion_paths: [],
    local_deletion_count: 2,
    remote_deletion_count: 0,
    local_syncable_file_count: 2,
    remote_syncable_file_count: 0,
    refusal_fingerprint: 'fp-open',
  };
}

function openBookAWithPerBookState() {
  backendOpenBookPath = bookA.path;
  useStore.getState().setBook(bookA);
  useStore.setState({ activeWorld: 'world-a', editingNoteId: 'note-a' });
}

describe('swapping the open book', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    mountCounts.sidebar = 0;
    mountCounts.llmJobTray = 0;
    useStore.getState().closeBook();
    usePinLockStore.setState({ status: null, modalOpen: false });
    apiMocks.allCategories.mockResolvedValue([]);
    apiMocks.unsortedNotes.mockResolvedValue([]);
    apiMocks.sidebarSummary.mockResolvedValue({ categories: [], unsorted_note_count: 0, category_note_counts: {} });
    apiMocks.listPlugins.mockResolvedValue([]);
    apiMocks.listTrackedBooks.mockResolvedValue([]);
    apiMocks.noteLoadIssues.mockImplementation(() =>
      Promise.resolve(loadIssuesByBookPath[backendOpenBookPath]));
    apiMocks.getPinLockStatus.mockImplementation(() =>
      backendOpenBookPath === bookA.path
        ? Promise.resolve(pinStatus('book A hint'))
        : Promise.reject(new Error('status unavailable')));
    pendingRefusalsByBookPath = {};
    apiMocks.pendingMassDeletionRefusals.mockImplementation(() =>
      Promise.resolve(pendingRefusalsByBookPath[backendOpenBookPath] ?? []));
  });

  /** From an open book A: close it, then open Cloud Book B (book B) through the picker. */
  async function closeBookAThenOpenCloudBookB() {
    openBookAWithPerBookState();
    render(<App />);
    await waitFor(() => expect(usePinLockStore.getState().status?.hint).toBe('book A hint'));

    act(() => useStore.getState().closeBook());
    apiMocks.cloudSyncProviderDescriptors.mockResolvedValue([
      { provider: 'drive', display_name: 'Drive', auth_url_base: '' },
    ]);
    apiMocks.cloudSyncProviderStatuses.mockResolvedValue([
      { provider: 'drive', display_name: 'Drive', connected: true, needs_reconnect: false, requires_loro: false, active_for_current_book: false },
    ]);
    apiMocks.listCloudBooks.mockResolvedValue({
      books: [{ book_id: 'b', name: 'Cloud Book B', updated_at: '2026-01-01T00:00:00Z', remote_root: 'r', layout: 'flat' }],
      unreadable_entries: [],
    });
    apiMocks.openCloudBook.mockImplementation(() => {
      backendOpenBookPath = bookB.path;
      return Promise.resolve(bookB);
    });
    dialogMocks.openDialog.mockResolvedValueOnce('/books');

    fireEvent.click(await screen.findByRole('button', { name: 'Load from Cloud' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Choose...' }));
    await waitFor(() => expect(screen.getByPlaceholderText('Choose a folder')).toHaveProperty('value', '/books'));
    fireEvent.click(await screen.findByRole('button', { name: /Cloud Book B/ }));
  }

  it('import-as-book remounts the workspace and clears book A state', async () => {
    openBookAWithPerBookState();
    useStore.setState({ view: 'packs' });
    render(<App />);

    // Dismiss book A's load-issues banner: the dismissal must not carry over to book B.
    await screen.findByText(/a\/broken\.md/);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    await waitFor(() => expect(usePinLockStore.getState().status?.hint).toBe('book A hint'));
    expect(mountCounts.sidebar).toBe(1);
    expect(mountCounts.llmJobTray).toBe(1);

    apiMocks.previewPack.mockResolvedValue({
      manifest: { id: 'b', name: 'Book B', version: '1.0.0', description: '', export_kind: 'book' },
      notes: [],
      category_suggestions: [],
    });
    apiMocks.importPackAsBook.mockImplementation(() => {
      backendOpenBookPath = bookB.path;
      return Promise.resolve(bookB);
    });
    dialogMocks.openDialog
      .mockResolvedValueOnce('/packs/b.synpack.json')
      .mockResolvedValueOnce('/books');

    fireEvent.click(screen.getByRole('button', { name: 'Import' }));
    fireEvent.click(screen.getByRole('button', { name: /choose pack file/i }));
    fireEvent.click(await screen.findByRole('button', { name: 'Create new book' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Create new book…' }));

    await screen.findByText(/b\/broken\.md/);
    expect(useStore.getState().book?.path).toBe(bookB.path);
    expect(useStore.getState().activeWorld).toBeNull();
    expect(useStore.getState().editingNoteId).toBeNull();
    expect(useStore.getState().view).toBe('unsorted');
    expect(usePinLockStore.getState().status).toBeNull();
    expect(mountCounts.sidebar).toBe(2);
    expect(mountCounts.llmJobTray).toBe(2);
    // The Packs view unmounts with the swap; the confirmation must still reach the new workspace.
    expect(await screen.findByText('Created book "Book B" from pack.')).toBeTruthy();
  });

  it('opening a cloud notebook after closing a book starts clean', async () => {
    await closeBookAThenOpenCloudBookB();

    await screen.findByText(/b\/broken\.md/);
    expect(useStore.getState().book?.path).toBe(bookB.path);
    expect(useStore.getState().activeWorld).toBeNull();
    expect(useStore.getState().editingNoteId).toBeNull();
    // Book B's status could not be read: book A's must not be shown in its place.
    expect(usePinLockStore.getState().status).toBeNull();
  });

  it('shows the mass-deletion dialog for a refusal recorded while the cloud notebook was opening', async () => {
    // The open-time pass refused and emitted its event before the workspace (and its listener) mounted.
    pendingRefusalsByBookPath[bookB.path] = [refusalRecordedWhileOpeningBookB()];
    await closeBookAThenOpenCloudBookB();

    expect(await screen.findByRole('alertdialog', { name: 'Confirm deleting 2 files' })).toBeTruthy();
    expect(useStore.getState().book?.path).toBe(bookB.path);
  });

  it('closing the workspace cancels a pending unlock prompt', async () => {
    openBookAWithPerBookState();
    render(<App />);
    await waitFor(() => expect(usePinLockStore.getState().status?.hint).toBe('book A hint'));

    let pendingUnlock: Promise<boolean> | undefined;
    act(() => {
      pendingUnlock = usePinLockStore.getState().requestUnlock();
    });
    act(() => useStore.getState().closeBook());

    await expect(pendingUnlock).resolves.toBe(false);
    expect(usePinLockStore.getState().modalOpen).toBe(false);
  });

  it('waits for the editor save before showing the book picker', async () => {
    openBookAWithPerBookState();
    useStore.setState({ view: 'editor' });
    const save = deferred<boolean>();
    editorMocks.saveBeforeSwitch.mockReturnValueOnce(save.promise).mockResolvedValueOnce(true);
    render(<App />);

    const button = screen.getByRole<HTMLButtonElement>('button', { name: 'Switch book' });
    fireEvent.click(button);
    expect(button.disabled).toBe(true);
    expect(apiMocks.listTrackedBooks).not.toHaveBeenCalled();

    await act(async () => { save.resolve(false); });
    expect(screen.getByText('Editor for book A')).toBeTruthy();
    expect(useStore.getState().book).toEqual(bookA);

    fireEvent.click(button);
    expect(await screen.findByText('No books are tracked on this device yet.')).toBeTruthy();
    expect(useStore.getState().book).toBeNull();
  });

  /** One tick sent and one queued behind it, as when a checklist sheet is closed right after. */
  async function tickTwoItemsOfATaskInBookA() {
    const checklist = {
      note_id: 'note-a', revision: 'r', progress: { done: 0, total: 2 },
      items: [0, 1].map((index) => ({ index, status: 'open', text: `item ${index}` })),
    };
    const firstTick = deferred<unknown>();
    const answer = { note: {}, checklist };
    apiMocks.noteChecklist.mockResolvedValue(checklist);
    apiMocks.setChecklistItemChecked.mockReturnValueOnce(firstTick.promise).mockResolvedValueOnce(answer);
    const queue = createChecklistTickQueue({ noteId: 'note-a', taskTitle: 'Task A', onStateChange: vi.fn(), onChecklistRead: vi.fn() });
    await queue.load();
    queue.tick(0, true);
    queue.tick(1, true);
    await waitFor(() => expect(apiMocks.setChecklistItemChecked).toHaveBeenCalledTimes(1));
    return { finishFirstTick: () => firstTick.resolve(answer) };
  }

  it('switching books waits for checklist ticks that are still queued', async () => {
    openBookAWithPerBookState();
    useStore.setState({ view: 'tasks', editingNoteId: null });
    render(<App />);
    const { finishFirstTick } = await tickTwoItemsOfATaskInBookA();

    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Switch book' })); });
    expect(useStore.getState().book).toEqual(bookA);

    await act(async () => { finishFirstTick(); });
    await waitFor(() => expect(useStore.getState().book).toBeNull());
    expect(apiMocks.setChecklistItemChecked).toHaveBeenCalledTimes(2);
  });

  it.each([[true, null], [false, bookA]])('switching books waits for the save of a note just left (saved: %s)', async (saved, bookAfterwards) => {
    openBookAWithPerBookState();
    useStore.setState({ view: 'search', editingNoteId: null });
    render(<App />);
    const leftNoteSave = deferred<boolean>();
    void createSerializedSaver({
      persistLatestContent: () => leftNoteSave.promise, readEditRevision: () => 1, markClean: vi.fn(), reportUnexpectedError: vi.fn(),
    }).save();

    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Switch book' })); });
    expect(useStore.getState().book).toEqual(bookA);

    await act(async () => { leftNoteSave.resolve(saved); });
    await waitFor(() => expect(screen.queryByRole<HTMLButtonElement>('button', { name: 'Switch book' })?.disabled ?? false).toBe(false));
    expect(useStore.getState().book).toEqual(bookAfterwards);
  });

  it('opening a note in another book waits for them too', async () => {
    openBookAWithPerBookState();
    const { finishFirstTick } = await tickTwoItemsOfATaskInBookA();
    apiMocks.openBook.mockImplementation(() => {
      expect(apiMocks.setChecklistItemChecked).toHaveBeenCalledTimes(2);
      return Promise.resolve(bookB);
    });

    const opening = openNoteInOtherBook({ bookPath: bookB.path, bookName: bookB.name, noteId: 'note-b' });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(apiMocks.openBook).not.toHaveBeenCalled();

    finishFirstTick();
    expect(await opening).toBe(true);
    expect(useStore.getState().book?.path).toBe(bookB.path);
  });

  it('shows which book is opening and prevents a second open while it is pending', async () => {
    const badges = { git: { is_repository: false, branch: null }, cloud: { known_provider_ids: [] } };
    apiMocks.listTrackedBooks.mockResolvedValue([bookA, bookB].map(({ name, path }) => ({
      name, path, available: true, status: null, ...badges,
    })));
    const opening = deferred<BookInfo>();
    apiMocks.openBook.mockReturnValueOnce(opening.promise);
    render(<App />);

    fireEvent.click(await screen.findByRole('button', { name: /Book A/ }));
    expect(screen.getByText('Opening Book A…')).toBeTruthy();
    const otherBook = screen.getByRole<HTMLButtonElement>('button', { name: /Book B/ });
    expect(otherBook.disabled).toBe(true);
    fireEvent.click(otherBook);
    expect(apiMocks.openBook).toHaveBeenCalledExactlyOnceWith(bookA.path);

    await act(async () => { opening.reject(new Error('Book folder unavailable')); });
    expect(await screen.findByText(/book folder unavailable/i)).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>('button', { name: /Book B/ }).disabled).toBe(false);
  });
});
