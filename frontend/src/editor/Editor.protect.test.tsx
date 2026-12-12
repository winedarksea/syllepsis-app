// Regression tests for paths that used to drop or overwrite the user's text: table load failures,
// source-mode CSV, merged saves while typing, outside changes (AI auto-apply, reload signal),
// failed unmount flushes, and a PIN session relocking over decrypted text.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { expectOwnNoteUpdate } from '../lib/ownNoteUpdates';
import { useStore } from '../lib/store';
import { usePinLockStore } from '../lib/pinLock';
import { useUnsavedEditRecoveryStore } from './unsavedEditRecovery';
import type { NoteDto, PinLockStatus, TableData } from '../types';
import { deferred, installLocalStorageStub, openTuckedSummaryField, unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  saveTableData: vi.fn<(id: string, rows: string[][], expectedCsvRevision: string) => Promise<string>>(),
  readTableData: vi.fn<(id: string) => Promise<TableData>>(),
  createCommentary: vi.fn(async () => ({ id: 'commentary-1' })),
  // Handlers registered through the mocked Tauri `listen`, by event name.
  tauriEventHandlers: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    mocks.tauriEventHandlers.set(name, handler);
    return () => mocks.tauriEventHandlers.delete(name);
  }),
}));

vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    saveTableData: mocks.saveTableData,
    readTableData: mocks.readTableData,
    createCommentary: mocks.createCommentary,
    listNotes: vi.fn(async () => []),
    noteNeighbors: vi.fn(async () => ({})),
    noteEditingFinished: vi.fn(async () => {}),
    noteEmbeddingDetails: vi.fn(async () => null),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24, confirmation_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
    assetData: vi.fn(async () => null),
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));
vi.mock('./MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

const TEXT_NOTE = unlockedNote();
const TABLE_NOTE = unlockedNote({ id: 'table-a', type: 'table', title: 'Table A', body: '' });
const PIN_NOTE = unlockedNote({ id: 'pin-note', title: 'Secret', body: 'decrypted words', pin_locked: true, unlocked: true });
const NOTES_BY_ID = new Map([TEXT_NOTE, TABLE_NOTE, PIN_NOTE].map((n) => [n.id, n]));

function pinStatus(unlocked: boolean): PinLockStatus {
  return { configured: true, hint: null, unlocked, idle_relock_minutes: 5, remembered_key_available: false, notes_recovered_from_stale_base: [] };
}

function unsavedChangesDot() {
  return screen.queryByTitle('Unsaved changes');
}

async function renderSourceNote(noteId = TEXT_NOTE.id, bodyText = 'baseline body') {
  const view = render(<Editor noteId={noteId} initialMode="source" />);
  const textarea = (await screen.findByDisplayValue(bodyText)) as HTMLTextAreaElement;
  return { view, textarea };
}

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  mocks.getNote.mockImplementation(async (id) => ({ ...NOTES_BY_ID.get(id)! }));
  mocks.updateNote.mockImplementation(async (note) => ({ ...note }));
  mocks.saveTableData.mockResolvedValue('revision-after-save');
  mocks.readTableData.mockResolvedValue({ rows: [['a1', 'a2']], csv_revision: 'revision-loaded' });
  useUnsavedEditRecoveryStore.setState({ recoveriesByNoteId: {} });
  mocks.tauriEventHandlers.clear();
  usePinLockStore.setState({ status: pinStatus(true) });
  useStore.setState({ pluginsLoaded: true, closeEditor: vi.fn(), openEditor: vi.fn() });
});

describe('table notes', () => {
  it('keeps a table read-only and never saves its cells when they failed to load', async () => {
    mocks.readTableData.mockRejectedValue(new Error('csv unreadable'));
    render(<Editor noteId={TABLE_NOTE.id} initialMode="edit" />);

    expect(await screen.findByText(/table data could not be loaded/i)).toBeTruthy();
    expect((screen.getByRole('button', { name: '+ Row' }) as HTMLButtonElement).disabled).toBe(true);

    fireEvent.change(screen.getByDisplayValue('Table A'), { target: { value: 'Renamed' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.saveTableData).not.toHaveBeenCalled();
  });

  it('opens source mode on the table CSV, not the empty note body', async () => {
    render(<Editor noteId={TABLE_NOTE.id} initialMode="source" />);
    await waitFor(() => expect(
      (document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement | null)?.value,
    ).toBe('a1,a2\n'));
  });

  it('stays in source mode with an error when the CSV is malformed', async () => {
    render(<Editor noteId={TABLE_NOTE.id} initialMode="edit" />);
    await screen.findByDisplayValue('a1');
    fireEvent.click(screen.getByRole('tab', { name: /^source$/i }));
    const textarea = document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement;
    fireEvent.change(textarea, { target: { value: 'a,"open' } });

    fireEvent.click(screen.getByRole('tab', { name: /^edit$/i }));

    expect(await screen.findByText(/unterminated quote/i)).toBeTruthy();
    expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('a,"open');
  });
});

describe('saving text notes', () => {
  // Core's update_note returns the in-memory note (body exactly as sent), and the file it wrote
  // reads back with the same trailing newlines. The default mock echoes the body, as core does.
  it('does not treat a body ending in a newline as a merged save', async () => {
    const { textarea } = await renderSourceNote();
    fireEvent.change(textarea, { target: { value: 'hello\n' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(unsavedChangesDot()).toBeNull());
    // A "merge" would switch to read mode and replace the textarea.
    expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('hello\n');
  });

  it('sends the baseline exactly as it reads back from disk, trailing newline included', async () => {
    const { textarea } = await renderSourceNote();
    fireEvent.change(textarea, { target: { value: 'hello\n' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(unsavedChangesDot()).toBeNull());

    fireEvent.change(textarea, { target: { value: 'hello\nworld' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(2));
    expect(mocks.updateNote.mock.calls[1][0].baseline_body).toBe('hello\n');
  });

  it('keeps text typed while a save that the backend merged was in flight', async () => {
    const { textarea } = await renderSourceNote();
    const firstSave = deferred<NoteDto>();
    mocks.updateNote.mockImplementationOnce(() => firstSave.promise);

    fireEvent.change(textarea, { target: { value: 'edit one' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    fireEvent.change(textarea, { target: { value: 'edit one edit two' } });

    firstSave.resolve({ ...TEXT_NOTE, body: 'remote line\nedit one' });

    // The editor stays dirty, so the autosave (1.5 s) persists the newer text.
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(2), { timeout: 4000 });
    expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('edit one edit two');
    const trailingSave = mocks.updateNote.mock.calls[1][0];
    expect(trailingSave.body).toBe('edit one edit two');
    // The text the first save sent is the common ancestor: core merges the remote line (on disk)
    // with "edit two" (editor) without applying "edit one" a second time.
    expect(trailingSave.baseline_body).toBe('edit one');
  });
});

describe('note changed outside the editor', () => {
  function emitNoteUpdated(noteId: string) {
    act(() => mocks.tauriEventHandlers.get('note-updated')?.({ payload: { note_id: noteId } }));
  }

  it('reloads a clean editor when an AI job auto-applies to this note', async () => {
    await renderSourceNote();
    await waitFor(() => expect(mocks.tauriEventHandlers.has('note-updated')).toBe(true));
    mocks.getNote.mockResolvedValueOnce({ ...TEXT_NOTE, body: 'applied rewrite' });

    emitNoteUpdated(TEXT_NOTE.id);

    expect(await screen.findByDisplayValue('applied rewrite')).toBeTruthy();
    expect(mocks.updateNote).not.toHaveBeenCalled();
  });

  it('ignores the note-updated event its own placement caused, keeping typed text and autosave', async () => {
    const { textarea } = await renderSourceNote();
    await waitFor(() => expect(mocks.tauriEventHandlers.has('note-updated')).toBe(true));
    fireEvent.change(textarea, { target: { value: 'typed words' } });

    expectOwnNoteUpdate(TEXT_NOTE.id);
    emitNoteUpdated(TEXT_NOTE.id);

    expect(screen.queryByText(/changed outside the editor/)).toBeNull();
    expect(mocks.getNote).toHaveBeenCalledTimes(1);
    expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('typed words');
    // A later, genuine outside change is still noticed.
    emitNoteUpdated(TEXT_NOTE.id);
    expect(await screen.findByText(/changed outside the editor/)).toBeTruthy();
  });

  it('ignores updates to other notes', async () => {
    await renderSourceNote();
    await waitFor(() => expect(mocks.tauriEventHandlers.has('note-updated')).toBe(true));
    emitNoteUpdated('some-other-note');
    expect(mocks.getNote).toHaveBeenCalledTimes(1);
  });

  it('keeps unsaved text and pauses saves instead of reloading or overwriting', async () => {
    const { textarea } = await renderSourceNote();
    await waitFor(() => expect(mocks.tauriEventHandlers.has('note-updated')).toBe(true));
    fireEvent.change(textarea, { target: { value: 'typed words' } });

    emitNoteUpdated(TEXT_NOTE.id);

    expect(await screen.findByText(/changed outside the editor/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText(/Choose a version above before saving/)).toBeTruthy();
    expect(mocks.updateNote).not.toHaveBeenCalled();
    expect(mocks.getNote).toHaveBeenCalledTimes(1);
    expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('typed words');
  });

  it('stores the typed text as a proposal before loading the applied version', async () => {
    const { textarea } = await renderSourceNote();
    await waitFor(() => expect(mocks.tauriEventHandlers.has('note-updated')).toBe(true));
    fireEvent.change(textarea, { target: { value: 'typed words' } });
    emitNoteUpdated(TEXT_NOTE.id);
    mocks.getNote.mockResolvedValueOnce({ ...TEXT_NOTE, body: 'applied rewrite' });

    fireEvent.click(await screen.findByRole('button', { name: /Load new version/ }));

    expect(await screen.findByDisplayValue('applied rewrite')).toBeTruthy();
    expect(mocks.createCommentary).toHaveBeenCalledWith(TEXT_NOTE.id, 'proposal', 'typed words');
    expect(unsavedChangesDot()).toBeNull();
  });

  it('keeps edited title and summary too when loading the new version', async () => {
    const { textarea } = await renderSourceNote();
    await waitFor(() => expect(mocks.tauriEventHandlers.has('note-updated')).toBe(true));
    fireEvent.change(openTuckedSummaryField(), { target: { value: 'my typed summary' } });
    fireEvent.change(screen.getByDisplayValue('Unlocked'), { target: { value: 'My typed title' } });
    fireEvent.change(textarea, { target: { value: 'typed words' } });
    emitNoteUpdated(TEXT_NOTE.id);
    mocks.getNote.mockResolvedValueOnce({ ...TEXT_NOTE, summary: 'AI summary' });

    fireEvent.click(await screen.findByRole('button', { name: /Load new version/ }));

    expect(await screen.findByDisplayValue('AI summary')).toBeTruthy();
    const keptTexts = mocks.createCommentary.mock.calls.map((call) => (call as unknown[])[2] as string).join('\n');
    expect(keptTexts).toContain('typed words');
    expect(keptTexts).toContain('my typed summary');
    expect(keptTexts).toContain('My typed title');
  });

  describe('book-wide external changes', () => {
    const OPEN_BOOK = { name: 'Book', path: '/books/open', book_id: 'book-1', open_warning: null };

    function emitBookWide() {
      act(() => mocks.tauriEventHandlers.get('notes-changed-externally')?.({
        payload: { book_root: OPEN_BOOK.path, note_ids: [], book_wide: true },
      }));
    }

    beforeEach(() => {
      useStore.setState({ book: OPEN_BOOK });
    });

    it('keeps autosaving typed text when the note itself did not change', async () => {
      const { textarea } = await renderSourceNote();
      await waitFor(() => expect(mocks.tauriEventHandlers.has('notes-changed-externally')).toBe(true));
      fireEvent.change(textarea, { target: { value: 'typed words' } });

      emitBookWide();
      await waitFor(() => expect(mocks.getNote).toHaveBeenCalledTimes(2));

      fireEvent.click(screen.getByRole('button', { name: 'Save' }));
      await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
      expect(mocks.updateNote.mock.calls[0][0].body).toBe('typed words');
      expect(screen.queryByText(/changed outside the editor/)).toBeNull();
    });

    it('pauses saves and asks when the stored note really changed', async () => {
      const { textarea } = await renderSourceNote();
      await waitFor(() => expect(mocks.tauriEventHandlers.has('notes-changed-externally')).toBe(true));
      fireEvent.change(textarea, { target: { value: 'typed words' } });
      mocks.getNote.mockResolvedValueOnce({ ...TEXT_NOTE, body: 'pulled by sync' });

      emitBookWide();

      expect(await screen.findByText(/changed outside the editor/)).toBeTruthy();
      expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('typed words');
    });
  });

  it('saves the typed text when the user keeps their version', async () => {
    const { textarea } = await renderSourceNote();
    await waitFor(() => expect(mocks.tauriEventHandlers.has('note-updated')).toBe(true));
    fireEvent.change(textarea, { target: { value: 'typed words' } });
    emitNoteUpdated(TEXT_NOTE.id);

    fireEvent.click(await screen.findByRole('button', { name: 'Keep my version' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[0][0].body).toBe('typed words');
  });

  it('treats a noteReloadSignal bump the same way: unsaved text stays', async () => {
    const { textarea } = await renderSourceNote();
    fireEvent.change(textarea, { target: { value: 'typed words' } });

    act(() => useStore.getState().bumpNoteReload());

    expect(await screen.findByText(/changed outside the editor/)).toBeTruthy();
    expect(mocks.getNote).toHaveBeenCalledTimes(1);
    expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('typed words');
  });
});

describe('failed final save on unmount', () => {
  it('keeps the typed text for a restore when the unmount save fails', async () => {
    const { view, textarea } = await renderSourceNote();
    mocks.updateNote.mockRejectedValueOnce(new Error('disk full'));
    fireEvent.change(textarea, { target: { value: 'words that must survive' } });

    view.unmount();

    await waitFor(() => expect(useUnsavedEditRecoveryStore.getState().recoveriesByNoteId[TEXT_NOTE.id]).toBeTruthy());
    expect(useUnsavedEditRecoveryStore.getState().recoveriesByNoteId[TEXT_NOTE.id].body).toBe('words that must survive');

    await renderSourceNote();
    expect(await screen.findByText(/could not be saved \(Error: disk full\)/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Restore unsaved changes' }));

    expect((document.querySelector('.editor-raw-textarea') as HTMLTextAreaElement).value).toBe('words that must survive');
    expect(unsavedChangesDot()).toBeTruthy();
    expect(useUnsavedEditRecoveryStore.getState().recoveriesByNoteId[TEXT_NOTE.id]).toBeUndefined();
  });
});

describe('PIN session relock', () => {
  it('clears decrypted text when the session relocks with nothing unsaved', async () => {
    await renderSourceNote(PIN_NOTE.id, 'decrypted words');

    act(() => usePinLockStore.setState({ status: pinStatus(false) }));

    expect(await screen.findByText(/summary and body are PIN-locked/)).toBeTruthy();
    expect(screen.queryByDisplayValue('decrypted words')).toBeNull();
  });

  it('keeps unsaved text on screen and asks to unlock instead of dropping it', async () => {
    const { textarea } = await renderSourceNote(PIN_NOTE.id, 'decrypted words');
    fireEvent.change(textarea, { target: { value: 'decrypted words plus more' } });

    act(() => usePinLockStore.setState({ status: pinStatus(false) }));

    expect(await screen.findByText(/PIN session locked before your changes were saved/)).toBeTruthy();
    expect(screen.getByDisplayValue('decrypted words plus more')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Unlock to save' })).toBeTruthy();

    mocks.updateNote.mockClear();
    act(() => usePinLockStore.setState({ status: pinStatus(true) }));
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalled());
    expect(mocks.updateNote.mock.calls[0][0].body).toBe('decrypted words plus more');
  });

  it('restores a lifecycle-lock draft after relock and unlock instead of losing it', async () => {
    const lockedPinNote = {
      ...PIN_NOTE,
      metadata: { ...PIN_NOTE.metadata, lifecycle: { lock: 'unlock_delay' as const } },
    };
    mocks.getNote.mockImplementation(async () => ({ ...lockedPinNote }));
    const { textarea } = await renderSourceNote(PIN_NOTE.id, 'decrypted words');
    fireEvent.change(textarea, { target: { value: 'decrypted words and a draft' } });

    act(() => usePinLockStore.setState({ status: pinStatus(false) }));
    await screen.findByText(/summary and body are PIN-locked/);
    act(() => usePinLockStore.setState({ status: pinStatus(true) }));

    expect(await screen.findByDisplayValue('decrypted words and a draft')).toBeTruthy();
  });
});

describe('recovery of a PIN-locked note', () => {
  it('offers unlock instead of a restore that would be saved into the hidden note', async () => {
    useUnsavedEditRecoveryStore.setState({
      recoveriesByNoteId: {
        [PIN_NOTE.id]: {
          noteId: PIN_NOTE.id, failureMessage: 'book is locked', title: 'Secret',
          summary: 'typed summary', body: 'typed plaintext', isTableCsv: false,
        },
      },
    });
    usePinLockStore.setState({ status: pinStatus(false) });
    mocks.getNote.mockImplementation(async () => ({ ...PIN_NOTE, unlocked: false, body: '', summary: '' }));
    render(<Editor noteId={PIN_NOTE.id} initialMode="source" />);

    expect(await screen.findByText(/could not be saved/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Restore unsaved changes' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Unlock to restore' })).toBeTruthy();
    expect(useUnsavedEditRecoveryStore.getState().recoveriesByNoteId[PIN_NOTE.id]).toBeTruthy();
  });

  it('keeps an unsaved title edit when the note is decrypted on unlock', async () => {
    usePinLockStore.setState({ status: pinStatus(false) });
    mocks.getNote.mockResolvedValueOnce({ ...PIN_NOTE, unlocked: false, body: '', summary: '' });
    render(<Editor noteId={PIN_NOTE.id} initialMode="source" />);
    await screen.findByText(/summary and body are PIN-locked/);
    mocks.updateNote.mockRejectedValue(new Error('disk full'));
    fireEvent.change(screen.getByDisplayValue('Secret'), { target: { value: 'Renamed while locked' } });

    act(() => usePinLockStore.setState({ status: pinStatus(true) }));

    expect(await screen.findByDisplayValue('decrypted words')).toBeTruthy();
    expect(screen.getByDisplayValue('Renamed while locked')).toBeTruthy();
  });
});
