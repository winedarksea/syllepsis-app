// Commit outcomes that leave part of a preview unsaved, and AI-split choices that feed the payload.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextImportView } from './text-import/TextImportView';
import { stubInMemoryLocalStorage } from '../lib/localStorageTestStub';
import { useStore } from '../lib/store';
import type { TextImportPreviewItem } from '../types';
import { assembleImportCommitItems } from './text-import/assembleImportCommitItems';
import { PASTED_TEXT_IMPORT_LABEL } from './text-import/importBatchOrigin';
import { remainingItemsAfterPartialCommit } from './text-import/partialCommitRemainder';
import {
  AVAILABLE_IMPORT_SPLIT_ROUTE,
  commitReport,
  committedTitles,
  job,
  preview,
  previewItem,
  stubTextImportApiDefaults,
} from './text-import/textImportTestFixtures';

const apiMocks = vi.hoisted(() => ({
  listNotes: vi.fn(),
  listPlugins: vi.fn(),
  llmRouteStatuses: vi.fn(),
  previewTextImport: vi.fn(),
  commitTextImport: vi.fn(),
  suggestTextImportCategories: vi.fn(),
  chunkTextImportForLlm: vi.fn(),
  enqueueImportLlmChunk: vi.fn(),
  getImportLlmJob: vi.fn(),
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
  apiMocks.llmRouteStatuses.mockResolvedValue([AVAILABLE_IMPORT_SPLIT_ROUTE]);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  // Reset, not clear: a test that fails early must not leave queued mockResolvedValueOnce values.
  vi.resetAllMocks();
  vi.restoreAllMocks();
});

async function previewText(titles: string[]) {
  apiMocks.previewTextImport.mockResolvedValueOnce(preview(titles));
  fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'source' } });
  fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
  await screen.findByText(`${titles.length} note${titles.length === 1 ? '' : 's'} ready.`, { exact: false });
}

/** One chunk per sent (accepted) item, so chunk N holds exactly the Nth sent item. */
function chunkEachItemSeparately() {
  apiMocks.chunkTextImportForLlm.mockImplementation(async (items: TextImportPreviewItem[]) =>
    items.map((item, index) => ({ index, heading: null, text: item.title, item_indices: [index], warnings: [] })),
  );
}

function completeJobsProposing(proposalTitles: string[]) {
  apiMocks.enqueueImportLlmChunk.mockImplementation(async (request: { chunk_index: number }) => ({
    ...job('complete', proposalTitles),
    chunk_index: request.chunk_index,
  }));
}

async function runAiSplit(expectedChunkCount: number) {
  fireEvent.click(screen.getByRole('checkbox', { name: 'Enable' }));
  fireEvent.click(await screen.findByRole('button', { name: /Run AI split/ }));
  await waitFor(() => expect(screen.getAllByRole('radio', { name: /AI proposal/ })).toHaveLength(expectedChunkCount));
}

describe('TextImportView AI split re-run', () => {
  it('commits every proposal of a re-run chunk, even after an earlier run had unchecks', async () => {
    chunkEachItemSeparately();
    completeJobsProposing(['First one', 'First two']);
    render(<TextImportView />);
    await previewText(['Alpha']);
    await runAiSplit(1);
    fireEvent.click(screen.getByRole('radio', { name: /AI proposal/ }));
    fireEvent.click(screen.getByRole('checkbox', { name: /First one/ }));

    completeJobsProposing(['Second one', 'Second two', 'Second three']);
    fireEvent.click(screen.getByRole('button', { name: 'Re-run' }));
    await screen.findByText(/Second three/);
    for (const checkbox of screen.getAllByRole('checkbox', { name: /Second/ })) {
      expect((checkbox as HTMLInputElement).checked).toBe(true);
    }

    fireEvent.click(screen.getByRole('button', { name: /Import 3 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(committedTitles(apiMocks.commitTextImport, 0)).toEqual(['Second one', 'Second two', 'Second three']);
  });
});

/** Titles of the items sent in the Nth `chunkTextImportForLlm` call. */
function chunkedTitles(callIndex: number): string[] {
  const sentItems = apiMocks.chunkTextImportForLlm.mock.calls[callIndex][0] as TextImportPreviewItem[];
  return sentItems.map((item) => item.title);
}

describe('TextImportView AI split input', () => {
  it('chunks only accepted items and maps chunk positions back to the preview', async () => {
    chunkEachItemSeparately();
    completeJobsProposing(['Gamma proposal']);
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta', 'Gamma']);
    fireEvent.click(screen.getAllByTitle('Excluded from import when toggled off')[1]);

    await runAiSplit(2);
    expect(chunkedTitles(apiMocks.chunkTextImportForLlm.mock.calls.length - 1)).toEqual(['Alpha', 'Gamma']);
    // Chunk 2 covers Gamma (preview position 2), so its AI side replaces Gamma, not Beta.
    fireEvent.click(screen.getAllByRole('radio', { name: /AI proposal/ })[1]);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(committedTitles(apiMocks.commitTextImport, 0)).toEqual(['Alpha', 'Gamma proposal']);
  });

  it('re-chunks after a title edit, dropping AI results only for the edited chunk', async () => {
    chunkEachItemSeparately();
    completeJobsProposing(['Proposal']);
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    await runAiSplit(2);
    fireEvent.click(screen.getAllByRole('radio', { name: /AI proposal/ })[1]);

    fireEvent.change(screen.getByDisplayValue('Beta'), { target: { value: 'Beta edited' } });
    // Until the re-chunk lands, the AI choice made for the old text must not be committable,
    // and nothing may be sent to the model: the chunks still hold the pre-edit text.
    expect(screen.getByRole('button', { name: /Import/ }).hasAttribute('disabled')).toBe(true);
    expect(screen.getByRole('button', { name: /Run AI split/ }).hasAttribute('disabled')).toBe(true);
    for (const rerun of screen.getAllByRole('button', { name: 'Re-run' })) {
      expect(rerun.hasAttribute('disabled')).toBe(true);
    }

    await waitFor(() => expect(screen.getAllByRole('radio', { name: /AI proposal/ })).toHaveLength(1));
    expect(chunkedTitles(apiMocks.chunkTextImportForLlm.mock.calls.length - 1)).toEqual(['Alpha', 'Beta edited']);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(committedTitles(apiMocks.commitTextImport, 0)).toEqual(['Alpha', 'Beta edited']);
  });
});

describe('TextImportView AI chunking failure', () => {
  it('offers a retry after a failed re-chunk and blocks running until it succeeds', async () => {
    chunkEachItemSeparately();
    completeJobsProposing(['Proposal']);
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    await runAiSplit(2);
    apiMocks.chunkTextImportForLlm.mockRejectedValueOnce(new Error('chunker offline'));

    fireEvent.change(screen.getByDisplayValue('Beta'), { target: { value: 'Beta edited' } });
    expect((await screen.findByRole('alert')).textContent).toMatch(/chunker offline/);
    expect(screen.getByRole('button', { name: /Run AI split/ }).hasAttribute('disabled')).toBe(true);
    expect(screen.getByRole('button', { name: /Import/ }).hasAttribute('disabled')).toBe(true);

    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(screen.getByRole('button', { name: /Import 2 notes/ }).hasAttribute('disabled')).toBe(false));
    expect(screen.queryByRole('alert')).toBeNull();
    expect(chunkedTitles(apiMocks.chunkTextImportForLlm.mock.calls.length - 1)).toEqual(['Alpha', 'Beta edited']);
  });
});

describe('TextImportView part-way failure with an AI split', () => {
  it('keeps exactly the unsaved notes editable, so a retry saves no note twice', async () => {
    chunkEachItemSeparately();
    completeJobsProposing(['Proposal one', 'Proposal two']);
    apiMocks.commitTextImport
      .mockResolvedValueOnce(commitReport({
        imported: ['n1'],
        imported_item_positions: [0],
        failure: { item_position: 1, message: 'disk full' },
      }))
      .mockResolvedValueOnce(commitReport({ imported: ['n2', 'n3', 'n4'], imported_item_positions: [0, 1, 2] }));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta', 'Gamma']);
    await runAiSplit(3);
    // Chunk 0 takes its two AI proposals: payload is [Proposal one, Proposal two, Beta, Gamma].
    fireEvent.click(screen.getAllByRole('radio', { name: /AI proposal/ })[0]);
    fireEvent.click(screen.getByRole('button', { name: /Import 4 notes/ }));

    await screen.findByText(/Imported 1 note before the import stopped: disk full/);
    // The saved proposal is gone; the AI-replaced original must not come back as an importable note.
    expect(screen.queryByDisplayValue('Proposal one')).toBeNull();
    expect(screen.queryByDisplayValue('Alpha')).toBeNull();
    expect(screen.getByDisplayValue('Proposal two')).toBeTruthy();
    expect(screen.getByDisplayValue('Beta')).toBeTruthy();
    expect(screen.getByDisplayValue('Gamma')).toBeTruthy();
    const retryButton = screen.getByRole('button', { name: /Import 3 notes/ });
    expect(retryButton.hasAttribute('disabled')).toBe(false);

    fireEvent.click(retryButton);
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect(committedTitles(apiMocks.commitTextImport, 1)).toEqual(['Proposal two', 'Beta', 'Gamma']);
    // The retry joins the first attempt's batch instead of starting a second import.
    expect(apiMocks.commitTextImport.mock.calls[0][0].origin).toEqual({ import_batch_label: PASTED_TEXT_IMPORT_LABEL });
    expect(apiMocks.commitTextImport.mock.calls[1][0].origin).toEqual({
      import_batch_id: commitReport({}).import_batch_id, import_batch_label: PASTED_TEXT_IMPORT_LABEL,
    });
  });

  it('drops chunk originals whose AI side was chosen even when every proposal was saved', async () => {
    chunkEachItemSeparately();
    completeJobsProposing(['Proposal one']);
    apiMocks.commitTextImport.mockResolvedValueOnce(commitReport({
      imported: ['n1'],
      imported_item_positions: [0],
      failure: { item_position: 1, message: 'disk full' },
    }));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    await runAiSplit(2);
    fireEvent.click(screen.getAllByRole('radio', { name: /AI proposal/ })[0]);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));

    await screen.findByText(/Imported 1 note before the import stopped/);
    expect(screen.queryByDisplayValue('Alpha')).toBeNull();
    expect(screen.getByDisplayValue('Beta')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Import 1 note/ }).hasAttribute('disabled')).toBe(false);
  });
});

describe('TextImportView part-way failure with an unmatched report', () => {
  it('locks Import when the saved positions cannot be traced back to the preview', async () => {
    apiMocks.commitTextImport.mockResolvedValueOnce(commitReport({
      imported: ['n1'],
      imported_item_positions: [5],
      failure: { item_position: 1, message: 'disk full' },
    }));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));

    await screen.findByText(/updating the preview failed/);
    expect(screen.getByRole('button', { name: /Import 2 notes/ }).hasAttribute('disabled')).toBe(true);
    expect(screen.getByText(/could not be matched to this preview/)).toBeTruthy();
  });
});

describe('remainingItemsAfterPartialCommit', () => {
  it('keeps switched-off items, drops declined proposals, and re-keys under the next generation', () => {
    const selection = {
      items: [
        { ...previewItem(0, 'Alpha'), accepted: true, preview_item_key: '1:0' },
        { ...previewItem(1, 'Beta'), accepted: false, preview_item_key: '1:1' },
        { ...previewItem(2, 'Gamma'), accepted: true, preview_item_key: '1:2' },
      ],
      chunkByPosition: new Map([[2, { index: 0, heading: null, text: 'Gamma', item_indices: [2], warnings: [] }]]),
      chunkSides: { 0: 'ai' as const },
      llmJobs: { 0: job('complete', ['Kept proposal', 'Declined proposal', 'Saved proposal']) },
      proposalChecks: { 0: [true, false, true] },
    };
    const sentEntries = assembleImportCommitItems(selection);
    expect(sentEntries.map((entry) => entry.item.title)).toEqual(['Alpha', 'Kept proposal', 'Saved proposal']);

    const remaining = remainingItemsAfterPartialCommit(selection, sentEntries, [sentEntries[0], sentEntries[2]], 2);
    expect(remaining.map((item) => [item.title, item.accepted, item.preview_item_key, item.index])).toEqual([
      ['Beta', false, '2:0', 0],
      ['Kept proposal', true, '2:1', 1],
    ]);
  });
});
