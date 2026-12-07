// The "possibly already in the book" check on preview items: shown per item, never applied on
// its own, re-checked after an edit, and honest about a wording-only check.

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextImportView } from './text-import/TextImportView';
import { useStore } from '../lib/store';
import type { ImportDuplicateCheckItem, ImportDuplicateCheckReport } from '../types';
import { preview, stubInMemoryLocalStorage, stubTextImportApiDefaults } from './text-import/textImportTestFixtures';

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
  return (items: ImportDuplicateCheckItem[]): Promise<ImportDuplicateCheckReport> =>
    Promise.resolve({
      items: items.map((item) => ({
        item_key: item.item_key,
        semantic_checked: true,
        matches: item.body.includes(repeatedText)
          ? [{ note_id: 'note-long-01', title: 'Long note', lexical_containment: 0.9, semantic_similarity: null }]
          : [],
      })),
      semantic_unavailable_reason: null,
      items_past_semantic_limit: 0,
      ...overrides,
    });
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

    await screen.findByText('Possibly already in the book:', { exact: false });
    const sent = apiMocks.checkTextImportDuplicates.mock.calls[0][0] as ImportDuplicateCheckItem[];
    expect(sent.map((item) => item.title)).toEqual(['Alpha', 'Beta']);
    expect(screen.getAllByText('Possibly already in the book:', { exact: false })).toHaveLength(1);
    // Informational only: both notes are still going in.
    expect(screen.getByText('2 notes ready.', { exact: false })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: "Don't import this one" }));
    expect(screen.getByText('1 note ready.', { exact: false })).toBeTruthy();
  });

  it('opens the matching note only after confirming that the preview will be left', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(reportMatching('Alpha body'));
    const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValueOnce(true);
    render(<TextImportView />);
    await previewText(['Alpha']);
    const link = await screen.findByRole('button', { name: 'Long note' });

    fireEvent.click(link);
    expect(openEditor).not.toHaveBeenCalled();
    fireEvent.click(link);
    expect(confirmSpy).toHaveBeenCalledTimes(2);
    expect(openEditor).toHaveBeenCalledWith('note-long-01');
  });

  it('re-checks only the edited item after typing pauses, and hides matches for the old text', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(reportMatching('Alpha body'));
    render(<TextImportView />);
    await previewText(['Alpha', 'Beta']);
    await screen.findByText('Possibly already in the book:', { exact: false });

    const alphaBody = screen.getByDisplayValue('Alpha body');
    fireEvent.change(alphaBody, { target: { value: 'Entirely new words' } });
    // The match was for the old text, so it disappears at once.
    expect(screen.queryByText('Possibly already in the book:', { exact: false })).toBeNull();

    await waitFor(() => expect(apiMocks.checkTextImportDuplicates).toHaveBeenCalledTimes(2));
    const resent = apiMocks.checkTextImportDuplicates.mock.calls[1][0] as ImportDuplicateCheckItem[];
    expect(resent.map((item) => item.body)).toEqual(['Entirely new words']);
  });

  it('says when the check compared wording only', async () => {
    apiMocks.checkTextImportDuplicates.mockImplementation(
      reportMatching('nothing', { semantic_unavailable_reason: 'no embedding model is available for this book' }),
    );
    render(<TextImportView />);
    await previewText(['Alpha']);
    await screen.findByText(
      'Duplicate check compared wording only (no embedding model is available for this book).',
    );
  });
});
