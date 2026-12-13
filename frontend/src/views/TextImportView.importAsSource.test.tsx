// "Import as source" on the Import page: Import waits for a title, the commit carries the source,
// and a retry of the unsaved remainder files it under the batch and source ids the first attempt
// minted. Every commit carries the batch label (see importBatchOrigin).

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextImportView } from './text-import/TextImportView';
import { useStore } from '../lib/store';
import type { TextImportCommitRequest } from '../types';
import { PASTED_TEXT_IMPORT_LABEL } from './text-import/importBatchOrigin';
import { commitReport, preview, stubInMemoryLocalStorage, stubTextImportApiDefaults } from './text-import/textImportTestFixtures';

const MINTED_SOURCE_ID = '01jf3k6w0000000000000000cd';
const MINTED_BATCH_ID = '01jf3k6w0000000000000000ef';

const apiMocks = vi.hoisted(() => ({
  listNotes: vi.fn(),
  listPlugins: vi.fn(),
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
  fireEvent.click(screen.getByRole('checkbox', { name: 'Import as source' }));
}

describe('TextImportView Import as source', () => {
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

  it('imports own notes with only the batch label when the toggle is off', async () => {
    await previewAsSource(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('checkbox', { name: 'Import as source' }));
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(commitRequest(0).origin).toEqual({ import_batch_label: PASTED_TEXT_IMPORT_LABEL });
  });
});
