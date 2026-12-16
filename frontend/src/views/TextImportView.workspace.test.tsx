// Import inside the real Workspace and navigation store: a commit never navigates away, and the
// draft (source, edited preview, unsaved remainder) survives leaving the view and coming back.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Workspace } from '../Workspace';
import { stubInMemoryLocalStorage } from '../lib/localStorageTestStub';
import { useStore } from '../lib/store';
import type { BookInfo, TextImportCommitRequest, TextImportReport } from '../types';
import { readNoteboxImportBatchPreference } from './import-review/noteboxImportBatchPreference';
import { readNoteboxScopePreference } from './noteboxScopePreference';
import { PASTED_TEXT_IMPORT_LABEL } from './text-import/importBatchOrigin';
import {
  commitReport,
  committedTitles,
  preview,
  stubTextImportApiDefaults,
} from './text-import/textImportTestFixtures';
import { takeImportDraft } from './text-import/importDraftStash';

const apiMocks = vi.hoisted(() => ({
  listNotes: vi.fn(),
  listPlugins: vi.fn(),
  llmRouteStatuses: vi.fn(),
  previewTextImport: vi.fn(),
  commitTextImport: vi.fn(),
  clearImportLlmJobs: vi.fn(),
  cancelImportLlmJob: vi.fn(),
  allCategories: vi.fn(),
  unsortedNotes: vi.fn(),
  checkTextImportDuplicates: vi.fn(),
  cancelTextImportDuplicateChecks: vi.fn(),
  importBatches: vi.fn(),
  readImportRecoveryCopy: vi.fn(),
}));

// Workspace-level calls this test does not care about (PIN status, sidebar data) never settle,
// so none of their handlers run against made-up data.
vi.mock('../lib/api', () => ({
  api: new Proxy(apiMocks, {
    get: (mocks, name: string) => mocks[name as keyof typeof mocks] ?? (() => new Promise(() => undefined)),
  }),
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));
vi.mock('../components/Sidebar', () => ({ Sidebar: () => <nav aria-label="Sidebar stub" /> }));
vi.mock('./SearchView', () => ({ SearchView: () => <p>Search stub</p> }));
vi.mock('../editor/Editor', () => ({
  Editor: ({ noteId }: { noteId: string }) => <p>Editor stub for {noteId}</p>,
}));

const BOOK: BookInfo = { name: 'Field notes', path: '/books/field-notes', book_id: 'book-1', open_warning: null };

beforeEach(() => {
  stubInMemoryLocalStorage(vi.stubGlobal);
  stubTextImportApiDefaults(apiMocks);
  useStore.getState().setBook(BOOK);
  useStore.setState({ categories: [], view: 'text_import' });
});

afterEach(() => {
  cleanup();
  takeImportDraft(BOOK.path);
  vi.unstubAllGlobals();
  vi.resetAllMocks();
});

async function previewThreeAndEditBeta() {
  apiMocks.previewTextImport.mockResolvedValueOnce(preview(['Alpha', 'Beta', 'Gamma']));
  fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'source' } });
  fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
  await screen.findByText('3 notes ready.', { exact: false });
  fireEvent.change(screen.getByDisplayValue('Beta'), { target: { value: 'Beta edited' } });
}

const PARTIAL_REPORT_WITH_FIRST_NOTE: Partial<TextImportReport> = {
  imported: ['n-alpha'],
  imported_item_positions: [0],
  first_note_id: 'n-alpha',
  failure: { item_position: 1, message: 'disk full' },
};

function goTo(view: 'search' | 'text_import') {
  act(() => useStore.getState().setView(view));
}

/** The plan's rule: the page never shows two primary buttons, enabled or not. */
function expectExactlyOnePrimaryButton() {
  expect(document.querySelectorAll('.btn--primary')).toHaveLength(1);
}

function previewCardInputsDisabled(): boolean[] {
  return screen.getAllByRole('textbox')
    .filter((element) => element.classList.contains('ti-title-input'))
    .map((element) => element.matches(':disabled'));
}

/** A commit that stays in flight until the test settles it. */
function holdNextCommit() {
  let resolveCommit: (report: TextImportReport) => void = () => undefined;
  apiMocks.commitTextImport.mockReturnValueOnce(new Promise((resolve) => { resolveCommit = resolve; }));
  return (report: TextImportReport) => resolveCommit(report);
}

function expectUnsavedRemainderOnScreen() {
  expect(screen.queryByDisplayValue('Alpha')).toBeNull();
  expect(screen.getByDisplayValue('Beta edited')).toBeTruthy();
  expect(screen.getByDisplayValue('Gamma')).toBeTruthy();
}

describe('TextImportView in the Workspace', () => {
  it('stays on Import after a part-way failure with first_note_id, and keeps the edited remainder', async () => {
    apiMocks.commitTextImport.mockResolvedValueOnce(commitReport(PARTIAL_REPORT_WITH_FIRST_NOTE));
    render(<Workspace />);
    await previewThreeAndEditBeta();
    fireEvent.click(screen.getByRole('button', { name: /Import 3 notes/ }));

    const panel = await screen.findByRole('alert', { name: 'Import result' });
    expect(panel.textContent).toMatch(/before the import stopped: disk full/);
    expect(panel.textContent).toMatch(/Saved · removed from the preview1/);
    expect(panel.textContent).toMatch(/Needs retry1/);
    expect(panel.textContent).toMatch(/Waiting1/);
    expect(useStore.getState().view).toBe('text_import');
    expect(screen.queryByText(/Editor stub/)).toBeNull();
    expectUnsavedRemainderOnScreen();

    goTo('search');
    await screen.findByText('Search stub');
    goTo('text_import');
    await screen.findByDisplayValue('Beta edited');
    expectUnsavedRemainderOnScreen();
    expect((screen.getByPlaceholderText(/Paste plain text/) as HTMLTextAreaElement).value).toBe('source');

    fireEvent.click(screen.getByRole('button', { name: 'Retry 2 notes' }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect(committedTitles(apiMocks.commitTextImport, 1)).toEqual(['Beta edited', 'Gamma']);
    // The retry files the remainder under the batch the first attempt started: one import to review.
    const originOfCall = (callIndex: number) => (apiMocks.commitTextImport.mock.calls[callIndex][0] as TextImportCommitRequest).origin;
    expect(originOfCall(0)).toEqual({ import_batch_label: PASTED_TEXT_IMPORT_LABEL });
    expect(originOfCall(1)).toEqual({ import_batch_id: commitReport({}).import_batch_id, import_batch_label: PASTED_TEXT_IMPORT_LABEL });
  });

  it('offers "Review imported notes" after full success, which lands on Notebox ▸ This import', async () => {
    apiMocks.commitTextImport.mockResolvedValueOnce(
      commitReport({ imported: ['n-alpha', 'n-beta', 'n-gamma'], imported_item_positions: [0, 1, 2], first_note_id: 'n-alpha' }),
    );
    render(<Workspace />);
    await previewThreeAndEditBeta();
    fireEvent.click(screen.getByRole('button', { name: /Import 3 notes/ }));

    await screen.findByText('Imported 3 notes.');
    expect(useStore.getState().view).toBe('text_import');
    expectExactlyOnePrimaryButton();
    fireEvent.click(screen.getByRole('button', { name: 'Review imported notes' }));
    expect(useStore.getState().view).toBe('unsorted');
    expect(readNoteboxScopePreference(BOOK)).toBe('this_import');
    expect(readNoteboxImportBatchPreference(BOOK)).toBe(commitReport({}).import_batch_id);

    goTo('text_import');
    await screen.findByText('Imported 3 notes.');
    // Still locked: the restored preview was saved in full, so importing it again would duplicate it.
    expect(screen.getByRole('button', { name: /Import 3 notes/ }).hasAttribute('disabled')).toBe(true);
  });

  it('applies a commit that finished while the view was closed, so a retry sends only unsaved notes', async () => {
    const resolveCommit = holdNextCommit();
    render(<Workspace />);
    await previewThreeAndEditBeta();
    fireEvent.click(screen.getByRole('button', { name: /Import 3 notes/ }));

    goTo('search');
    await screen.findByText('Search stub');
    await act(async () => { resolveCommit(commitReport(PARTIAL_REPORT_WITH_FIRST_NOTE)); });
    goTo('text_import');

    await screen.findByRole('alert', { name: 'Import result' });
    expectUnsavedRemainderOnScreen();
    fireEvent.click(screen.getByRole('button', { name: 'Retry 2 notes' }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));
    expect(committedTitles(apiMocks.commitTextImport, 1)).toEqual(['Beta edited', 'Gamma']);
  });

  it('keeps pasted source text across a trip to Search', async () => {
    render(<Workspace />);
    fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'pasted draft' } });
    goTo('search');
    await screen.findByText('Search stub');
    goTo('text_import');
    expect((await screen.findByPlaceholderText(/Paste plain text/) as HTMLTextAreaElement).value).toBe('pasted draft');
  });

  it('pauses Import while the source differs from the preview until the user refreshes or keeps it', async () => {
    render(<Workspace />);
    await previewThreeAndEditBeta();
    fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'replaced source' } });

    await screen.findByText(/changed since this preview/);
    expect(screen.getByRole('button', { name: /Import 3 notes/ }).hasAttribute('disabled')).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Keep edited preview' }));
    expect(screen.queryByText(/changed since this preview/)).toBeNull();
    expect(screen.getByRole('button', { name: /Import 3 notes/ }).hasAttribute('disabled')).toBe(false);
    expect(screen.getByDisplayValue('Beta edited')).toBeTruthy();
  });
  it('styles exactly one button as primary in every state of the page', async () => {
    apiMocks.commitTextImport.mockResolvedValueOnce(commitReport(PARTIAL_REPORT_WITH_FIRST_NOTE));
    render(<Workspace />);
    expectExactlyOnePrimaryButton();
    await previewThreeAndEditBeta();
    expectExactlyOnePrimaryButton();

    fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'replaced source' } });
    await screen.findByText(/changed since this preview/);
    expectExactlyOnePrimaryButton();
    expect(screen.getByRole('button', { name: 'Refresh preview' }).classList.contains('btn--primary')).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Keep edited preview' }));

    fireEvent.click(screen.getByRole('button', { name: /Import 3 notes/ }));
    await screen.findByRole('button', { name: 'Retry 2 notes' });
    expectExactlyOnePrimaryButton();
    expect(screen.getByRole('button', { name: 'Retry 2 notes' }).classList.contains('btn--primary')).toBe(true);

    // Category placement with no category chosen disables Retry; it must not stay primary.
    fireEvent.change(screen.getByRole('combobox', { name: 'Placement' }), { target: { value: 'category' } });
    expect(screen.getByRole('button', { name: 'Retry 2 notes' }).hasAttribute('disabled')).toBe(true);
    expectExactlyOnePrimaryButton();
  });

  it('keeps preview cards read-only while a commit runs, also after returning to a stashed draft', async () => {
    const resolveCommit = holdNextCommit();
    render(<Workspace />);
    await previewThreeAndEditBeta();
    expect(previewCardInputsDisabled()).toEqual([false, false, false]);
    fireEvent.click(screen.getByRole('button', { name: /Import 3 notes/ }));
    await waitFor(() => expect(previewCardInputsDisabled()).toEqual([true, true, true]));
    expect(screen.getAllByTitle('Remove from import')[0].matches(':disabled')).toBe(true);

    goTo('search');
    await screen.findByText('Search stub');
    goTo('text_import');
    await screen.findByDisplayValue('Beta edited');
    expect(previewCardInputsDisabled()).toEqual([true, true, true]);

    await act(async () => { resolveCommit(commitReport(PARTIAL_REPORT_WITH_FIRST_NOTE)); });
    await waitFor(() => expect(previewCardInputsDisabled()).toEqual([false, false]));
    expectUnsavedRemainderOnScreen();
  });

  it('sends the file status and aliases only with the attempt that saved the first note', async () => {
    const frontmatter = { created: null, updated: null, tags: ['travel'], aliases: ['Chen'], status: 'done' as const };
    apiMocks.previewTextImport.mockResolvedValueOnce({ ...preview(['Alpha', 'Beta', 'Gamma']), frontmatter });
    apiMocks.commitTextImport.mockResolvedValueOnce(commitReport(PARTIAL_REPORT_WITH_FIRST_NOTE));
    render(<Workspace />);
    fireEvent.change(screen.getByPlaceholderText(/Paste plain text/), { target: { value: 'source' } });
    fireEvent.click(screen.getByRole('button', { name: /Preview import/ }));
    fireEvent.click(await screen.findByRole('button', { name: /Import 3 notes/ }));
    fireEvent.click(await screen.findByRole('button', { name: 'Retry 2 notes' }));
    await waitFor(() => expect(apiMocks.commitTextImport).toHaveBeenCalledTimes(2));

    const sentFrontmatter = apiMocks.commitTextImport.mock.calls.map(([request]) => request.frontmatter);
    expect(sentFrontmatter[0]).toEqual(frontmatter);
    expect(sentFrontmatter[1]).toEqual({ ...frontmatter, aliases: [], status: null });
  });
});
