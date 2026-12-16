import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextImportView } from './text-import/TextImportView';
import { useImportLlmSplit } from './text-import/useImportLlmSplit';
import { chunksWithPreviewPositions } from './text-import/llmChunkSource';
import { pollImportLlmJobUntilDone, VANISHED_JOB_ERROR } from './text-import/importLlmJobPolling';
import { keySuggestionsByItem, toEditableImportItems } from './text-import/previewItemKeys';
import { assembleImportCommitItems, savedCommitEntriesFor } from './text-import/assembleImportCommitItems';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { stubInMemoryLocalStorage } from '../lib/localStorageTestStub';
import { useStore } from '../lib/store';
import { PASTED_TEXT_IMPORT_LABEL } from './text-import/importBatchOrigin';
import type { TextImportPreviewItem } from '../types';
import {
  commitReport,
  job,
  preview,
  previewItem,
  stubTextImportApiDefaults,
} from './text-import/textImportTestFixtures';
import { answerConfirmDialog, queryConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';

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
  readTextImportFile: vi.fn(),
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
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  vi.restoreAllMocks();
});

describe('pollImportLlmJobUntilDone', () => {
  const noWait = () => Promise.resolve();

  it('ends with a failed job when the backend no longer knows the job', async () => {
    const fetchJob = vi.fn().mockResolvedValue(null);
    const outcome = await pollImportLlmJobUntilDone({
      initialJob: job('running'),
      fetchJob,
      isGenerationStale: () => false,
      onProgress: vi.fn(),
      wait: noWait,
    });
    expect(outcome.kind).toBe('vanished');
    expect(outcome.kind !== 'stale' && outcome.job.status).toBe('failed');
    expect(outcome.kind !== 'stale' && outcome.job.error).toBe(VANISHED_JOB_ERROR);
    expect(fetchJob).toHaveBeenCalledTimes(1);
  });

  it('drops results once the preview generation is superseded', async () => {
    let stale = false;
    const fetchJob = vi.fn().mockImplementation(async () => {
      stale = true; // a reset lands while the request is in flight
      return job('complete', ['From old preview']);
    });
    const onProgress = vi.fn();
    const outcome = await pollImportLlmJobUntilDone({
      initialJob: job('queued'),
      fetchJob,
      isGenerationStale: () => stale,
      onProgress,
      wait: noWait,
    });
    expect(outcome).toEqual({ kind: 'stale' });
    expect(onProgress).not.toHaveBeenCalled();
  });
});

describe('keySuggestionsByItem', () => {
  it('translates backend positions into stable item keys', () => {
    const keyed = keySuggestionsByItem(
      [{ name: 'garden', label: 'Garden', score: 2, item_indices: [0, 2, 9] }],
      ['1:0', '1:1', '1:2'],
    );
    expect(keyed).toEqual([{ name: 'garden', score: 2, itemKeys: ['1:0', '1:2'] }]);
  });
});

describe('chunksWithPreviewPositions', () => {
  it('translates accepted-subset positions back to preview positions', () => {
    const chunk = { index: 0, heading: null, text: 'A\n\nC', item_indices: [0, 1], warnings: [] };
    expect(chunksWithPreviewPositions([chunk], [0, 2])[0].item_indices).toEqual([0, 2]);
  });

  it('refuses a chunk position that was never sent', () => {
    const chunk = { index: 0, heading: null, text: 'A', item_indices: [3], warnings: [] };
    expect(() => chunksWithPreviewPositions([chunk], [0, 2])).toThrow(/not sent/);
  });
});

describe('useImportLlmSplit', () => {
  const items = toEditableImportItems([previewItem(0, 'A')], 1);

  function renderSplit() {
    apiMocks.chunkTextImportForLlm.mockResolvedValue([
      { index: 0, heading: null, text: 'A', item_indices: [0], warnings: [] },
    ]);
    apiMocks.enqueueImportLlmChunk.mockResolvedValue(job('queued'));
    return renderHook(() =>
      useImportLlmSplit({ items, previewGeneration: 1, onError: vi.fn(), onChoiceEdited: vi.fn() }),
    );
  }

  async function startRun(result: ReturnType<typeof renderSplit>['result']) {
    act(() => result.current.setEnabled(true));
    await waitFor(() => expect(result.current.chunks).not.toBeNull());
    vi.useFakeTimers();
    await act(async () => {
      result.current.runAll();
      await Promise.resolve();
    });
    expect(result.current.running).toBe(true);
  }

  it('stops running when the polled job disappears', async () => {
    apiMocks.getImportLlmJob.mockResolvedValue(null);
    const { result } = renderSplit();
    await startRun(result);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });
    expect(result.current.running).toBe(false);
    expect(result.current.jobs[0]?.status).toBe('failed');
  });

  it('clears a kept chunk\'s unsettled job when an edit to another chunk cancels the run', async () => {
    const twoItems = toEditableImportItems([previewItem(0, 'A'), previewItem(1, 'B')], 1);
    apiMocks.chunkTextImportForLlm.mockImplementation(async (sent: TextImportPreviewItem[]) =>
      sent.map((item, index) => ({ index, heading: null, text: item.title, item_indices: [index], warnings: [] })));
    apiMocks.enqueueImportLlmChunk.mockResolvedValue(job('queued'));
    apiMocks.getImportLlmJob.mockResolvedValue(job('running'));
    const { result, rerender } = renderHook(
      ({ items: currentItems }) =>
        useImportLlmSplit({ items: currentItems, previewGeneration: 1, onError: vi.fn(), onChoiceEdited: vi.fn() }),
      { initialProps: { items: twoItems } },
    );
    await startRun(result);
    expect(result.current.jobs[0]?.status).toBe('queued');

    rerender({ items: [twoItems[0], { ...twoItems[1], title: 'B edited' }] });
    expect(result.current.chunksAreStale).toBe(true);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });
    expect(result.current.chunks?.[1].text).toBe('B edited');
    expect(result.current.running).toBe(false);
    // Chunk 0 is unchanged and kept, but its job will never be polled again: it reads as not run.
    expect(result.current.jobs).toEqual({});
  });

  it('Cancel stops the running chunk job in the backend and shows it as cancelled', async () => {
    apiMocks.getImportLlmJob.mockResolvedValueOnce(job('running')).mockResolvedValue(job('cancelled'));
    const { result } = renderSplit();
    await startRun(result);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });

    act(() => result.current.cancel());
    expect(apiMocks.cancelImportLlmJob).toHaveBeenCalledWith('job-1');
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });

    expect(result.current.running).toBe(false);
    expect(result.current.jobs[0]?.status).toBe('cancelled');
  });

  it('ignores a poll result that arrives after the preview was reset', async () => {
    apiMocks.getImportLlmJob.mockResolvedValue(job('complete', ['Stale proposal']));
    const { result } = renderSplit();
    await startRun(result);
    act(() => result.current.reset());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(apiMocks.getImportLlmJob).not.toHaveBeenCalled();
    expect(result.current.jobs).toEqual({});
    expect(result.current.proposalChecks).toEqual({});
    expect(result.current.running).toBe(false);
  });
});

describe('TextImportView', () => {
  async function previewText(titles: string[]) {
    apiMocks.previewTextImport.mockResolvedValueOnce(preview(titles));
    fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'source' } });
    fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
    await screen.findByText(`${titles.length} note${titles.length === 1 ? '' : 's'} ready.`, { exact: false });
  }

  it('applies a category suggestion to the same notes after an earlier note is removed', async () => {
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta', 'Gamma']);
    apiMocks.suggestTextImportCategories.mockResolvedValue([
      { name: 'greek', label: 'Greek', score: 1, item_indices: [2] },
    ]);
    fireEvent.click(screen.getByRole('button', { name: /Suggest categories/ }));
    const applyButton = await screen.findByRole('button', { name: 'Apply to 1' });

    fireEvent.click(screen.getAllByTitle('Remove from import')[0]);
    fireEvent.click(applyButton);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));

    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    const committed = apiMocks.commitTextImport.mock.calls[0][0].items as TextImportPreviewItem[];
    expect(committed.map((item) => [item.title, item.categories])).toEqual([
      ['Beta', []],
      ['Gamma', ['greek']],
    ]);
  });

  it('labels the batch Pasted text once the picked file\'s text is replaced in the box', async () => {
    vi.mocked(openDialog).mockResolvedValueOnce('/notes/journal.md');
    apiMocks.readTextImportFile.mockResolvedValueOnce('journal text');
    render(<TextImportView />);
    fireEvent.click(screen.getByRole('button', { name: 'Choose file' }));
    await screen.findByText('Loaded journal.md.');

    await previewText(['Alpha']);
    fireEvent.click(screen.getByRole('button', { name: /Import 1 note/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(1));
    expect(apiMocks.commitTextImport.mock.calls[0][0].origin).toEqual({ import_batch_label: PASTED_TEXT_IMPORT_LABEL });
  });

  it('asks before a re-run preview discards edits, and only when there are edits', async () => {
    renderConfirmDialogHost();
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    await previewText(['Alpha', 'Beta']);
    expect(queryConfirmDialog()).toBeNull();

    fireEvent.click(screen.getAllByTitle('Remove from import')[0]);
    fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
    await answerConfirmDialog(false);
    expect(apiMocks.previewTextImport).toHaveBeenCalledTimes(2);
    expect(screen.getByText('1 note ready.', { exact: false })).toBeTruthy();
  });

  it('keeps the preview editable after a commit error, since nothing was written', async () => {
    apiMocks.commitTextImport.mockRejectedValueOnce('disk full');
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));

    await screen.findByText(/disk full/);
    expect(screen.getByRole('button', { name: /Import 2 notes/ }).hasAttribute('disabled')).toBe(false);
    expect(screen.getByDisplayValue('Alpha')).toBeTruthy();
    expect(screen.getByDisplayValue('Beta')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect(apiMocks.commitTextImport.mock.calls[1][0].items.map((item: TextImportPreviewItem) => item.title))
      .toEqual(['Alpha', 'Beta']);
  });

  it('locks Import after a fully successful commit until the preview is re-run', async () => {
    apiMocks.commitTextImport.mockResolvedValueOnce(
      commitReport({ imported: ['n1', 'n2'], imported_item_positions: [0, 1] }),
    );
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));

    await screen.findByText('Imported 2 notes.');
    expect(screen.getByRole('button', { name: /Import 2 notes/ }).hasAttribute('disabled')).toBe(true);
    expect(screen.getAllByText(/These notes were imported/).length).toBeGreaterThan(0);

    await previewText(['Alpha', 'Beta']);
    expect(screen.getByRole('button', { name: /Import 2 notes/ }).hasAttribute('disabled')).toBe(false);
  });

  it('removes the saved notes from the preview after a part-way failure, and keeps the rest for retry', async () => {
    apiMocks.commitTextImport
      .mockResolvedValueOnce(commitReport({
        imported: ['n1'],
        imported_item_positions: [1],
        failure: { item_position: 2, message: 'disk full' },
      }))
      .mockResolvedValueOnce(commitReport({ imported: ['n2', 'n3'], imported_item_positions: [0, 1] }));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta', 'Gamma', 'Delta']);
    fireEvent.click(screen.getByRole('button', { name: /Import 4 notes/ }));

    await screen.findByText(/Imported 1 note before the import stopped: disk full/);
    expect(screen.queryByDisplayValue('Beta')).toBeNull();
    expect(screen.getByDisplayValue('Alpha')).toBeTruthy();
    expect(screen.getByDisplayValue('Gamma')).toBeTruthy();
    expect(screen.getByDisplayValue('Delta')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Import 3 notes/ }).hasAttribute('disabled')).toBe(false);
    // The remainder must join the saved notes, so their provenance cannot change before the retry.
    expect(screen.getByRole('button', { name: 'My writing' }).matches(':disabled')).toBe(true);

    fireEvent.click(screen.getByRole('button', { name: /Import 3 notes/ }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect(apiMocks.commitTextImport.mock.calls[1][0].items.map((item: TextImportPreviewItem) => item.title))
      .toEqual(['Alpha', 'Gamma', 'Delta']);
  });

  it('reports a part-way failure before any note was saved without removing anything', async () => {
    apiMocks.commitTextImport.mockResolvedValueOnce(commitReport({
      imported: [],
      imported_item_positions: [],
      failure: { item_position: 0, message: 'disk full' },
    }));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    fireEvent.click(screen.getByRole('button', { name: /Import 2 notes/ }));

    await screen.findByText(/Nothing was imported: disk full/);
    expect(screen.getByDisplayValue('Alpha')).toBeTruthy();
    expect(screen.getByDisplayValue('Beta')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Import 2 notes/ }).hasAttribute('disabled')).toBe(false);
  });
});

describe('savedCommitEntriesFor', () => {
  const sentEntries = [
    { item: previewItem(0, 'Alpha'), source: { kind: 'editable_item' as const, preview_item_key: '1:0' } },
    { item: previewItem(1, 'Beta'), source: { kind: 'editable_item' as const, preview_item_key: '1:1' } },
  ];

  it('maps saved payload positions back to the sent entries', () => {
    expect(savedCommitEntriesFor([1], sentEntries)).toEqual([sentEntries[1]]);
  });

  it('refuses a saved position the payload never contained', () => {
    expect(() => savedCommitEntriesFor([2], sentEntries)).toThrow(/payload position 2/);
  });
});

describe('assembleImportCommitItems', () => {
  it('tags each payload item with its source so saved items can be traced back', () => {
    const items = [
      { ...previewItem(0, 'Alpha'), accepted: true, preview_item_key: '1:0' },
      { ...previewItem(1, 'Beta'), accepted: false, preview_item_key: '1:1' },
      { ...previewItem(2, 'Gamma'), accepted: true, preview_item_key: '1:2' },
    ];
    const entries = assembleImportCommitItems({
      items,
      chunkByPosition: new Map(),
      chunkSides: {},
      llmJobs: {},
      proposalChecks: {},
    });
    expect(entries.map((entry) => [entry.item.index, entry.item.title, entry.source])).toEqual([
      [0, 'Alpha', { kind: 'editable_item', preview_item_key: '1:0' }],
      [1, 'Gamma', { kind: 'editable_item', preview_item_key: '1:2' }],
    ]);
  });
});
