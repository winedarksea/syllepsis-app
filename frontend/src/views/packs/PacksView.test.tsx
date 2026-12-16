import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { stubInMemoryLocalStorage } from '../../lib/localStorageTestStub';
import { PacksView } from './PacksView';
import { useStore } from '../../lib/store';
import { resetPlatformBooksFolderCache } from '../../lib/platformBooksFolder';
import type { BookInfo, ExportPreview, ImportPreview, ImportReport, NoteResolution } from '../../types';

const mocks = vi.hoisted(() => ({
  openDialog: vi.fn(), saveDialog: vi.fn(), requestConfirmation: vi.fn(), awaitAllPendingBookWrites: vi.fn(),
  previewPack: vi.fn(), importPack: vi.fn(), exportPack: vi.fn(), previewPackExport: vi.fn(),
  importPackAsBook: vi.fn(), platformBooksFolder: vi.fn(),
}));

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: mocks.openDialog, save: mocks.saveDialog }));
vi.mock('../../lib/api', () => ({ api: mocks }));
vi.mock('../../lib/confirmDialogStore', () => ({ requestConfirmation: mocks.requestConfirmation }));
vi.mock('../../lib/pendingBookWrites', () => ({ awaitAllPendingBookWrites: mocks.awaitAllPendingBookWrites }));
vi.mock('../../components/Icon', () => ({ Icon: () => null }));

const ALL_RESOLUTIONS: NoteResolution[] = ['skip', 'overwrite', 'merge', 'commentary', 'duplicate'];
const BOOK: BookInfo = { name: 'Garden', path: '/books/garden', book_id: 'book-1', open_warning: null };
const PACK_PATH = '/packs/handbook.synpack.json';
const IMPORT_REPORT: ImportReport = {
  imported: [], skipped_locally_modified: [], skipped_pin_locked: [], skipped_merge_unavailable: [],
  created_categories: [], overwritten: [], merged: [], commentary_created: [], duplicated: [],
};

function exportPreview(overrides: Partial<ExportPreview> = {}): ExportPreview {
  return { notes: 12, categories: 2, locked_notes: 0, hidden_notes: 0, commentary: 0, ...overrides };
}

function note(id: string, title: string, status: ImportPreview['notes'][number]['status'], overrides = {}) {
  return { id, title, status, locked: false, available_resolutions: status === 'locally_modified' ? ALL_RESOLUTIONS : [], ...overrides };
}

function importPreview(notes: ImportPreview['notes'], overrides: Partial<ImportPreview> = {}): ImportPreview {
  return {
    manifest: { id: 'handbook', name: 'Field handbook', version: '1.1.0', description: '', export_kind: 'pack' },
    notes, category_suggestions: [], ...overrides,
  };
}

const button = (name: string | RegExp) => screen.getByRole<HTMLButtonElement>('button', { name });

async function choosePack() {
  render(<PacksView />);
  mocks.openDialog.mockResolvedValueOnce(PACK_PATH);
  fireEvent.click(button('Import'));
  fireEvent.click(button('Choose pack file…'));
  await screen.findByText('Field handbook · v1.1.0');
}

beforeEach(() => {
  vi.clearAllMocks();
  stubInMemoryLocalStorage(vi.stubGlobal);
  resetPlatformBooksFolderCache();
  mocks.awaitAllPendingBookWrites.mockResolvedValue(true);
  mocks.requestConfirmation.mockResolvedValue(true);
  mocks.platformBooksFolder.mockResolvedValue(null); // Desktop: the writer picks a folder.
  mocks.previewPackExport.mockResolvedValue(exportPreview());
  mocks.saveDialog.mockResolvedValue('/packs/out.synpack.json');
  mocks.exportPack.mockImplementation(async (spec) => ({ manifest: { ...spec, export_kind: 'pack' }, skippedLockedNotes: 0 }));
  mocks.importPack.mockResolvedValue(IMPORT_REPORT);
  mocks.previewPack.mockResolvedValue(importPreview([
    note('new-1', 'New note', 'new'), note('update-1', 'Updated note', 'update'), note('local-1', 'My edit', 'locally_modified'),
  ]));
  const category = (name: string, hidden = false) => ({ name, long_name: name, heading_level: 1, hidden_in_lists: hidden });
  act(() => useStore.setState({ book: BOOK, categories: [category('garden'), category('soil'), category('journal', true)] }));
});
afterEach(cleanup);

describe('exporting a pack', () => {
  it('asks for contents first, and for nothing from core until something is chosen', async () => {
    render(<PacksView />);
    expect(button('Save pack…').disabled).toBe(true);
    expect(screen.getByText('Choose at least one category.')).toBeTruthy();
    expect(screen.getByLabelText('#journal (hidden)')).toBeTruthy();
    expect(mocks.previewPackExport).not.toHaveBeenCalled();

    fireEvent.click(screen.getByLabelText('#garden'));
    fireEvent.click(screen.getByLabelText('#soil'));
    expect(await screen.findByText('12 notes · 2 categories')).toBeTruthy();
    expect(screen.getByText('Hidden notes stay out. No commentary included.')).toBeTruthy();
  });

  it('saves under a suggested id, then offers the same pack’s next version', async () => {
    render(<PacksView />);
    fireEvent.click(screen.getByLabelText('#garden'));
    fireEvent.change(screen.getByLabelText('Pack name'), { target: { value: 'Field handbook' } });
    await waitFor(() => expect(button('Save pack…').disabled).toBe(false));
    fireEvent.click(button('Save pack…'));
    expect(await screen.findByText('Saved “Field handbook” 1.0.0.')).toBeTruthy();
    expect(mocks.exportPack).toHaveBeenCalledWith({
      id: 'field-handbook', name: 'Field handbook', version: '1.0.0', description: '', categories: ['garden'], note_ids: [],
      export_all: false, include_commentary: false, locked_note_handling: 'skip',
    }, '/packs/out.synpack.json');
    expect(button(/ID and version/).textContent).toContain('field-handbook · 1.0.1');

    cleanup();
    render(<PacksView />);
    expect(screen.getByLabelText<HTMLInputElement>('Pack name').value).toBe('Field handbook');
    expect(button(/^Categories #garden/)).toBeTruthy();
    expect(button(/ID and version/).textContent).toContain('field-handbook · 1.0.1');
  });

  it('skips locked notes by default and writes readable copies only after a counted confirmation', async () => {
    mocks.previewPackExport.mockResolvedValue(exportPreview({ locked_notes: 2, hidden_notes: 1 }));
    render(<PacksView />);
    fireEvent.click(button('Whole book'));
    expect(await screen.findByText('2 locked notes skipped. 1 hidden note stays out. No commentary included.')).toBeTruthy();
    fireEvent.change(screen.getByLabelText('PIN-locked notes'), { target: { value: 'decrypt' } });
    expect(screen.getByText(/Anyone who gets the file can read them/)).toBeTruthy();
    await waitFor(() => expect(button('Save pack…').disabled).toBe(false));

    mocks.requestConfirmation.mockResolvedValueOnce(false);
    fireEvent.click(button('Save pack…'));
    await waitFor(() => expect(mocks.requestConfirmation).toHaveBeenCalledTimes(1));
    expect(mocks.requestConfirmation.mock.calls[0][0].message).toContain('2 locked notes');
    await waitFor(() => expect(button('Save pack…').disabled).toBe(false));
    expect(mocks.exportPack).not.toHaveBeenCalled();

    fireEvent.click(button('Save pack…'));
    await waitFor(() => expect(mocks.exportPack).toHaveBeenCalledTimes(1));
    expect(mocks.exportPack.mock.calls[0][0]).toMatchObject({ export_all: true, locked_note_handling: 'decrypt' });
  });

  it('goes back to skipping locked notes when the contents change', async () => {
    mocks.previewPackExport.mockResolvedValue(exportPreview({ locked_notes: 2 }));
    render(<PacksView />);
    fireEvent.click(button('Whole book'));
    await waitFor(() => expect(screen.getByLabelText<HTMLSelectElement>('PIN-locked notes').disabled).toBe(false));
    fireEvent.change(screen.getByLabelText('PIN-locked notes'), { target: { value: 'decrypt' } });
    fireEvent.click(button('Categories'));
    expect(screen.getByLabelText<HTMLSelectElement>('PIN-locked notes').value).toBe('skip');
  });

  it('makes no pack from a book with an unsaved note', async () => {
    render(<PacksView />);
    fireEvent.click(button('Whole book'));
    await waitFor(() => expect(button('Save pack…').disabled).toBe(false));
    mocks.awaitAllPendingBookWrites.mockResolvedValue(false);
    fireEvent.click(button('Save pack…'));
    expect((await screen.findByRole('alert')).textContent).toContain('could not be saved');
    expect(mocks.saveDialog).not.toHaveBeenCalled();
  });
});

describe('importing a pack', () => {
  it('keeps local edits unless told otherwise, and sends only what will be written', async () => {
    await choosePack();
    expect(screen.getByLabelText<HTMLSelectElement>('My edit').value).toBe('skip');
    expect(screen.getByText('Your local edit will be kept.')).toBeTruthy();
    fireEvent.click(button('Import 2 notes into Garden'));
    await waitFor(() => expect(mocks.importPack).toHaveBeenCalledWith(PACK_PATH, {
      selected_note_ids: ['update-1', 'new-1'], category_map: {}, resolutions: {},
    }));
  });

  it.each(ALL_RESOLUTIONS.filter((resolution) => resolution !== 'skip'))('sends a local edit resolved as %s', async (resolution) => {
    await choosePack();
    fireEvent.change(screen.getByLabelText('My edit'), { target: { value: resolution } });
    expect(screen.queryByText('Your local edit will be kept.')).toBeNull();
    fireEvent.click(button('Import 3 notes into Garden'));
    await waitFor(() => expect(mocks.importPack).toHaveBeenCalledWith(PACK_PATH, {
      selected_note_ids: ['local-1', 'update-1', 'new-1'], category_map: {}, resolutions: { 'local-1': resolution },
    }));
  });

  it('offers only what core will honor, and says why a note is protected', async () => {
    mocks.previewPack.mockResolvedValue(importPreview([
      note('sealed', 'Sealed note', 'locally_modified', { locked: true, available_resolutions: ['skip', 'duplicate'] }),
    ]));
    await choosePack();
    const choice = screen.getByLabelText<HTMLSelectElement>('Sealed note');
    expect([...choice.options].map((option) => option.value)).toEqual(['skip', 'duplicate']);
    expect(screen.getByText('Locked in this book')).toBeTruthy();
    expect(button(/^Import 0 notes/).disabled).toBe(true);
  });

  it('leaves out an unticked note, and maps categories', async () => {
    mocks.previewPack.mockResolvedValue(importPreview(
      [note('new-1', 'New note', 'new'), note('new-2', 'Other note', 'new')],
      { category_suggestions: [{ incoming: 'dirt', suggested_local: 'soil' }, { incoming: 'bees', suggested_local: null }] },
    ));
    await choosePack();
    fireEvent.click(button(/^2 new notes/));
    fireEvent.click(screen.getByLabelText('Other note'));
    fireEvent.click(button(/^Category mapping/));
    fireEvent.change(screen.getByLabelText('#bees'), { target: { value: 'garden' } });
    fireEvent.click(button('Import 1 note into Garden'));
    await waitFor(() => expect(mocks.importPack).toHaveBeenCalledWith(PACK_PATH, {
      selected_note_ids: ['new-1'], category_map: { dirt: 'soil', bees: 'garden' }, resolutions: {},
    }));
  });

  it('forgets choices made for the previous pack', async () => {
    await choosePack();
    fireEvent.change(screen.getByLabelText('My edit'), { target: { value: 'overwrite' } });
    mocks.openDialog.mockResolvedValueOnce('/packs/b.synpack.json');
    fireEvent.click(button('Change pack file'));
    await waitFor(() => expect(mocks.previewPack).toHaveBeenLastCalledWith('/packs/b.synpack.json'));
    await waitFor(() => expect(screen.getByLabelText<HTMLSelectElement>('My edit').value).toBe('skip'));
  });

  it('creates a book from the whole pack only once this book’s notes are on disk', async () => {
    const newBook: BookInfo = { ...BOOK, name: 'Field handbook', path: '/books/field-handbook', book_id: 'book-2' };
    mocks.importPackAsBook.mockResolvedValue(newBook);
    await choosePack();
    fireEvent.click(button('Create new book'));
    expect(screen.getByText(/The whole pack goes in: 3 notes\./)).toBeTruthy();

    mocks.openDialog.mockResolvedValue('/books');
    mocks.awaitAllPendingBookWrites.mockResolvedValueOnce(false);
    fireEvent.click(button('Create new book…'));
    expect((await screen.findByRole('alert')).textContent).toContain('nothing was imported');
    expect(mocks.importPackAsBook).not.toHaveBeenCalled();
    expect(useStore.getState().book).toEqual(BOOK);

    fireEvent.click(button('Create new book…'));
    await waitFor(() => expect(useStore.getState().book).toEqual(newBook));
    expect(mocks.importPackAsBook).toHaveBeenCalledWith(PACK_PATH, '/books', 'Field handbook');
  });

  it('stays in this book when the new one cannot be made', async () => {
    mocks.importPackAsBook.mockRejectedValue('That folder already exists');
    await choosePack();
    fireEvent.click(button('Create new book'));
    mocks.openDialog.mockResolvedValue('/books');
    fireEvent.click(button('Create new book…'));
    expect((await screen.findByRole('alert')).textContent).toBe('That folder already exists');
    expect(useStore.getState().book).toEqual(BOOK);
  });
});
