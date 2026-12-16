// "Import as source" on the Import page: Import waits for a title, the commit carries the source,
// and a retry of the unsaved remainder files it under the batch and source ids the first attempt
// minted. Every commit carries the batch label (see importBatchOrigin).

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { TextImportView } from './text-import/TextImportView';
import { useConfirmDialogStore } from '../lib/confirmDialogStore';
import { stubInMemoryLocalStorage } from '../lib/localStorageTestStub';
import { useStore } from '../lib/store';
import type { TextImportCommitRequest } from '../types';
import { PASTED_TEXT_IMPORT_LABEL } from './text-import/importBatchOrigin';
import { commitReport, preview, stubTextImportApiDefaults } from './text-import/textImportTestFixtures';

const MINTED_SOURCE_ID = '01jf3k6w0000000000000000cd';
const MINTED_BATCH_ID = '01jf3k6w0000000000000000ef';

const apiMocks = vi.hoisted(() => ({
  listNotes: vi.fn(),
  listPlugins: vi.fn(),
  readTextImportFile: vi.fn(),
  llmRouteStatuses: vi.fn(),
  previewTextImport: vi.fn(),
  commitTextImport: vi.fn(),
  suggestTextImportCategories: vi.fn(),
  clearImportLlmJobs: vi.fn(),
  cancelImportLlmJob: vi.fn(),
  allCategories: vi.fn(),
  unsortedNotes: vi.fn(),
  checkTextImportDuplicates: vi.fn(),
  cancelTextImportDuplicateChecks: vi.fn(),
  importBatches: vi.fn(),
  readImportRecoveryCopy: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

beforeEach(() => {
  stubInMemoryLocalStorage(vi.stubGlobal);
  useStore.setState({ categories: [], openEditor: vi.fn() });
  stubTextImportApiDefaults(apiMocks);
  apiMocks.suggestTextImportCategories.mockResolvedValue([]);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.resetAllMocks();
});

const commitRequest = (callIndex: number) => apiMocks.commitTextImport.mock.calls[callIndex][0] as TextImportCommitRequest;

async function previewAsSource(titles: string[]) {
  apiMocks.previewTextImport.mockResolvedValueOnce(preview(titles));
  render(<TextImportView />);
  fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'source text' } });
  fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
  await screen.findByText(`${titles.length} notes ready.`, { exact: false });
  fireEvent.click(screen.getByRole('button', { name: 'External source' }));
}

describe('TextImportView Who wrote this?', () => {
  it('waits for a source title, then sends the source with the commit', async () => {
    await previewAsSource(['Alpha', 'Beta']);
    const importButton = screen.getByRole('button', { name: /Import 2 notes/ });
    expect(importButton.hasAttribute('disabled')).toBe(true);
    expect(screen.getByText('Give the source a title to import it as a source.')).toBeTruthy();

    fireEvent.change(screen.getByLabelText('Source title'), { target: { value: 'Chen et al.' } });
    fireEvent.change(screen.getByLabelText('Kind'), { target: { value: 'article' } });
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));

    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(commitRequest(0).origin).toEqual({
      import_batch_label: PASTED_TEXT_IMPORT_LABEL,
      import_as_source: true,
      source: { title: 'Chen et al.', kind: 'article' },
    });
  });

  it('retries the unsaved remainder under the batch and source ids the first attempt minted', async () => {
    const mintedIds = { import_batch_id: MINTED_BATCH_ID, source_id: MINTED_SOURCE_ID };
    apiMocks.commitTextImport
      .mockResolvedValueOnce(commitReport({
        imported: ['n1'], imported_item_positions: [0], failure: { item_position: 1, message: 'disk full' }, ...mintedIds,
      }))
      .mockResolvedValueOnce(commitReport({ imported: ['n2'], imported_item_positions: [0], ...mintedIds }));
    await previewAsSource(['Alpha', 'Beta']);
    fireEvent.change(screen.getByLabelText('Source title'), { target: { value: 'Chen et al.' } });
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await screen.findByText(/Imported 1 note before the import stopped/);

    fireEvent.click(screen.getByRole('button', { name: /Import 1 note/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect(commitRequest(0).origin?.source?.source_id).toBeUndefined();
    expect(commitRequest(0).origin?.import_batch_id).toBeUndefined();
    expect(commitRequest(1).origin).toEqual({
      import_batch_id: MINTED_BATCH_ID,
      import_batch_label: PASTED_TEXT_IMPORT_LABEL,
      import_as_source: true,
      source: { source_id: MINTED_SOURCE_ID, title: 'Chen et al.', kind: 'text' },
    });
    expect(commitRequest(1).items.map((item) => item.title)).toEqual(['Beta']);
  });

  it('imports own notes with only the batch label', async () => {
    await previewAsSource(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: 'My writing' }));
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(commitRequest(0).origin).toEqual({ import_batch_label: PASTED_TEXT_IMPORT_LABEL });
  });
});

describe('TextImportView Keep all as reference', () => {
  const keepSwitch = () => screen.getByRole<HTMLButtonElement>('switch', { name: 'Keep all as reference' });
  const keepsAll = () => keepSwitch().getAttribute('aria-checked') === 'true';

  it('is off for a source, previews its effect, and is sent again for the remainder of a part-way import', async () => {
    apiMocks.commitTextImport
      .mockResolvedValueOnce(commitReport({ imported: ['n1'], imported_item_positions: [0], failure: { item_position: 1, message: 'disk full' } }))
      .mockResolvedValueOnce(commitReport({ imported: ['n2'], imported_item_positions: [0] }));
    await previewAsSource(['Alpha', 'Beta']);
    fireEvent.change(screen.getByLabelText('Source title'), { target: { value: 'Chen et al.' } });
    expect(keepsAll()).toBe(false);
    fireEvent.click(keepSwitch());
    expect(screen.getByText(/^2 notes will stay outside the manuscript\./)).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await screen.findByText(/Imported 1 note before the import stopped/);
    // The rest joins the saved notes, so the choice is fixed until a new preview.
    expect(keepsAll() && keepSwitch().disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: /Import 1 note/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect([commitRequest(0).keep_as_reference, commitRequest(1).keep_as_reference]).toEqual([true, true]);
  });

  it('is off and unavailable with a placement, and works for the writer\'s own notes', async () => {
    useStore.setState({ categories: [{ name: 'lab', long_name: 'Lab', heading_level: 1, hidden_in_lists: false }] });
    await previewAsSource(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: 'My writing' }));
    fireEvent.click(keepSwitch());
    const placement = screen.getByRole('combobox', { name: 'Placement' });
    fireEvent.change(placement, { target: { value: 'category' } });
    expect(keepsAll()).toBe(false);
    expect(keepSwitch().disabled).toBe(true);
    expect(screen.getByText(/^Not available with this placement/)).toBeTruthy();
    fireEvent.change(screen.getByRole('combobox', { name: 'Category' }), { target: { value: 'lab' } });
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(commitRequest(0)).not.toHaveProperty('keep_as_reference');
    expect(commitRequest(0).placement).toEqual({ kind: 'category', category: 'lab' });
  });
});

describe('TextImportView after a part-way import', () => {
  const LAB = { name: 'lab', long_name: 'Lab', heading_level: 1, hidden_in_lists: false };
  const LOCK_REASON = /^Kept as it was for the notes already saved/;
  const select = (name: string) => screen.getByRole<HTMLSelectElement>('combobox', { name });
  const describedBy = (element: HTMLElement) => (element.getAttribute('aria-describedby') ?? '').split(' ')
    .map((id) => document.getElementById(id)?.textContent).join(' ');

  async function importPartWay() {
    apiMocks.commitTextImport
      .mockResolvedValueOnce(commitReport({
        imported: ['n1'], imported_item_positions: [0], failure: { item_position: 1, message: 'disk full' }, import_batch_id: MINTED_BATCH_ID,
      }))
      .mockResolvedValueOnce(commitReport({ imported: ['n2'], imported_item_positions: [0], import_batch_id: MINTED_BATCH_ID }));
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await screen.findByText(/Imported 1 note before the import stopped/);
  }

  async function previewOwnNotes() {
    useStore.setState({ categories: [LAB] });
    await previewAsSource(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: 'My writing' }));
  }

  it('locks Placement with the reason, until a new preview', async () => {
    await previewOwnNotes();
    expect(select('Placement').disabled).toBe(false);
    fireEvent.click(screen.getByRole('switch', { name: 'Keep all as reference' }));
    await importPartWay();
    expect(select('Placement').disabled).toBe(true);
    expect(describedBy(select('Placement'))).toMatch(LOCK_REASON);

    apiMocks.previewTextImport.mockResolvedValueOnce(preview(['Alpha', 'Beta']));
    fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
    // The remainder counts as edited, so a new preview asks first.
    await waitFor(() => expect(useConfirmDialogStore.getState().pendingRequests).toHaveLength(1));
    const { pendingRequests, answerRequest } = useConfirmDialogStore.getState();
    answerRequest(pendingRequests[0].requestId, true);
    await waitFor(() => expect(select('Placement').disabled).toBe(false));
  });

  it('locks the chosen category too, and sends it again for the rest', async () => {
    await previewOwnNotes();
    fireEvent.change(select('Placement'), { target: { value: 'category' } });
    fireEvent.change(select('Category'), { target: { value: 'lab' } });
    await importPartWay();
    expect(select('Category').disabled).toBe(true);
    expect(describedBy(select('Category'))).toMatch(LOCK_REASON);
    fireEvent.click(screen.getByRole('button', { name: /Import 1 note/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect(commitRequest(1).placement).toEqual({ kind: 'category', category: 'lab' });
  });

  it('locks Placement while a commit runs, since it may stop part-way', async () => {
    await previewOwnNotes();
    apiMocks.commitTextImport.mockReturnValueOnce(new Promise(() => {}));
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await waitFor(() => expect(select('Placement').disabled).toBe(true));
    expect(screen.queryByText(LOCK_REASON)).toBeNull();
  });

  it('keeps the batch label when the source text is edited and the edited preview kept', async () => {
    vi.mocked(openDialog).mockResolvedValueOnce('/books/trials.md');
    apiMocks.readTextImportFile.mockResolvedValueOnce('text from the file');
    apiMocks.previewTextImport.mockResolvedValueOnce(preview(['Alpha', 'Beta']));
    render(<TextImportView />);
    fireEvent.click(screen.getByRole('button', { name: /Choose file/ }));
    await screen.findByText('Loaded trials.md.');
    fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
    await screen.findByText('2 notes ready.', { exact: false });
    await importPartWay();
    fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'edited text' } });
    fireEvent.click(await screen.findByRole('button', { name: 'Keep edited preview' }));
    fireEvent.click(screen.getByRole('button', { name: /Import 1 note/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect([commitRequest(0).origin, commitRequest(1).origin]).toEqual([
      { import_batch_label: 'trials.md' },
      { import_batch_id: MINTED_BATCH_ID, import_batch_label: 'trials.md' },
    ]);
  });
});
