// The "possibly already in the book" check on preview items: shown per item, never applied on
// its own, re-checked after an edit, and honest about a wording-only check.

import { cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextImportView } from './text-import/TextImportView';
import { stubInMemoryLocalStorage } from '../lib/localStorageTestStub';
import { useStore } from '../lib/store';
import type { ImportDuplicateCheckItem, ImportDuplicateCheckReport } from '../types';
import { DUPLICATE_CHECK_PAGE_SIZE, useImportDuplicateCheck } from './text-import/useImportDuplicateCheck';
import { toEditableImportItems } from './text-import/previewItemKeys';
import { preview, stubTextImportApiDefaults } from './text-import/textImportTestFixtures';
import { queryConfirmDialog, renderConfirmDialogHost } from '../components/confirmDialogTestHelpers';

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
  getNote: vi.fn(),
  renderNoteMarkdown: vi.fn(),
}));

vi.mock('../lib/api', () => ({ api: apiMocks }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const openEditor = vi.fn();

beforeEach(() => {
  stubInMemoryLocalStorage(vi.stubGlobal);
  useStore.setState({ categories: [], openEditor });
  stubTextImportApiDefaults(apiMocks);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  vi.restoreAllMocks();
});

/** Reports a match with "Long note" for every item whose body contains `repeatedText`. */
function reportMatching(repeatedText: string, overrides: Partial<ImportDuplicateCheckReport> = {}) {
  return (_scopeId: string, items: ImportDuplicateCheckItem[]): Promise<ImportDuplicateCheckReport> =>
    Promise.resolve({
      items: items.map((item) => ({
        item_key: item.item_key,
        semantic_coverage: overrides.semantic_unavailable_reason ? 'unavailable' : 'checked',
        matches: item.body.includes(repeatedText)
          ? [{ note_id: 'note-long-01', title: 'Long note', lexical_containment: 0.9, semantic_similarity: null }]
          : [],
      })),
      semantic_unavailable_reason: null,
      notes_compared_by_wording_only: 0,
      ...overrides,
    });
}

function sentItems(callIndex: number): ImportDuplicateCheckItem[] {
  return apiMocks.checkTextImportDuplicates.mock.calls[callIndex][1] as ImportDuplicateCheckItem[];
}

async function previewText(titles: string[]) {
  apiMocks.previewTextImport.mockResolvedValueOnce(preview(titles));
  fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'source' } });
  fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
  await screen.findByText(`${titles.length} note${titles.length === 1 ? '' : 's'} ready.`, { exact: false });
}

describe('TextImportView duplicate check', () => {
  it('flags a repeated item without skipping it, and unticks it in one click', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(reportMatching('Alpha body'));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);

    await screen.findByText('Already in the book:', { exact: false });
    expect(sentItems(0).map((item) => item.title)).toEqual(['Alpha', 'Beta']);
    expect(screen.getAllByText('Already in the book:', { exact: false })).toHaveLength(1);
    // Informational only: both notes are still going in.
    expect(screen.getByText('2 notes ready.', { exact: false })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: "Don't import this one" }));
    expect(screen.getByText('1 note ready.', { exact: false })).toBeTruthy();
  });

  it('peeks the matching note in place: no navigation, no discard prompt, and the edited preview stays', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(reportMatching('Alpha body'));
    apiMocks.getNote.mockResolvedValue({ id: 'note-long-01', type: 'note', title: 'Long note', summary: '', body: 'Alpha body, and more.' } as never);
    apiMocks.renderNoteMarkdown.mockResolvedValue('<p>Alpha body, and more.</p>' as never);
    renderConfirmDialogHost();
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    fireEvent.click(screen.getAllByTitle('Remove from import')[1]);

    fireEvent.click(await screen.findByRole('button', { name: 'Long note' }));
    const peek = await screen.findByRole('dialog');
    expect(peek.textContent).toContain('Already in the book');
    expect(openEditor).not.toHaveBeenCalled();
    expect(queryConfirmDialog()).toBeNull();
    expect(screen.getByText('1 note ready.', { exact: false })).toBeTruthy();
  });

  it('re-checks only the edited item after typing pauses, and hides matches for the old text', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(reportMatching('Alpha body'));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    await screen.findByText('Already in the book:', { exact: false });

    const alphaBody = screen.getByDisplayValue('Alpha body');
    fireEvent.change(alphaBody, { target: { value: 'Entirely new words' } });
    // The match was for the old text, so it disappears at once.
    expect(screen.queryByText('Already in the book:', { exact: false })).toBeNull();

    await waitFor(() => expect(apiMocks.checkTextImportDuplicates).toHaveBeenCalledTimes(2));
    expect(sentItems(1).map((item) => item.body)).toEqual(['Entirely new words']);
  });

  it('says when the check compared wording only', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(
      reportMatching('nothing', { semantic_unavailable_reason: 'no embedding model is available for this book' }),
    );
    render(<TextImportView />);
    await previewText(['Alpha']);
    await screen.findByText(
      'Duplicate check compared wording only for 1 item (no embedding model is available for this book).',
    );
  });

  it('keeps the wording-only notice after an edit re-check of another item', async () => {
    apiMocks.checkTextImportDuplicates
      .mockImplementationOnce(reportMatching('nothing', { semantic_unavailable_reason: 'worker stopped' }))
      .mockImplementation((_scopeId: string, items: ImportDuplicateCheckItem[]) => Promise.resolve({
        items: items.map((item) => ({ item_key: item.item_key, semantic_coverage: 'too_short', matches: [] })),
        semantic_unavailable_reason: null,
        notes_compared_by_wording_only: 0,
      }));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    await screen.findByText('Duplicate check compared wording only for 2 items (worker stopped).');

    fireEvent.change(screen.getByDisplayValue('Alpha body'), { target: { value: 'short' } });
    await waitFor(() => expect(apiMocks.checkTextImportDuplicates).toHaveBeenCalledTimes(2));
    await screen.findByText('Duplicate check compared wording only for 1 item (worker stopped).');
  });

  it('reports notes that were not yet embedded', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(
      reportMatching('nothing', { notes_compared_by_wording_only: 3 }),
    );
    render(<TextImportView />);
    await previewText(['Alpha']);
    await screen.findByText('3 notes not yet embedded were compared by wording only.');
  });

  it('ignores a late answer for a preview that was replaced', async () => {
    let answerFirstPreview: (report: ImportDuplicateCheckReport) => void = () => undefined;
    apiMocks.checkTextImportDuplicates
      .mockImplementationOnce(() => new Promise((resolve) => { answerFirstPreview = resolve; }))
      .mockImplementation(reportMatching('nothing'));
    render(<TextImportView />);
    await previewText(['Alpha']);
    await previewText(['Alpha', 'Beta']);
    await waitFor(() => expect(apiMocks.checkTextImportDuplicates).toHaveBeenCalledTimes(2));
    const firstScope = apiMocks.checkTextImportDuplicates.mock.calls[0][0];
    expect(apiMocks.checkTextImportDuplicates.mock.calls[1][0]).not.toEqual(firstScope);

    // Same item key text in both previews would otherwise accept the stale match.
    const staleItemKey = sentItems(0)[0].item_key;
    answerFirstPreview({
      items: [{
        item_key: staleItemKey,
        semantic_coverage: 'unavailable',
        matches: [{ note_id: 'n', title: 'Stale', lexical_containment: 1, semantic_similarity: null }],
      }],
      semantic_unavailable_reason: 'superseded by a newer preview',
      notes_compared_by_wording_only: 0,
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(screen.queryByText('Already in the book:', { exact: false })).toBeNull();
    expect(screen.queryByText(/superseded/)).toBeNull();
  });

  it('cancels its backend checks when the view closes', async () => {
    render(<TextImportView />);
    await previewText(['Alpha']);
    await waitFor(() => expect(apiMocks.checkTextImportDuplicates).toHaveBeenCalledTimes(1));
    const scopeId = apiMocks.checkTextImportDuplicates.mock.calls[0][0];
    cleanup();
    expect(apiMocks.cancelTextImportDuplicateChecks).toHaveBeenCalledWith(scopeId);
  });

  it('sends a large preview in pages instead of failing on the backend limit', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(reportMatching('nothing'));
    const titles = Array.from({ length: DUPLICATE_CHECK_PAGE_SIZE + 1 }, (_, index) => `Item ${index}`);
    const items = toEditableImportItems(preview(titles).items, 1);
    renderHook(() => useImportDuplicateCheck(items, 1));
    await waitFor(() => expect(apiMocks.checkTextImportDuplicates).toHaveBeenCalledTimes(2));
    expect(sentItems(0)).toHaveLength(DUPLICATE_CHECK_PAGE_SIZE);
    expect(sentItems(1)).toHaveLength(1);
  });
});
