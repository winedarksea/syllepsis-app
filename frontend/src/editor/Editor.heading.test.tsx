// The note heading (title, summary, category chips) inside the full Editor: an empty summary is
// tucked into Details behind "Add summary", and wide-bodied notes (tables) widen the heading.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import type { NoteDto } from '../types';
import { installLocalStorageStub, openTuckedSummaryField, unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn(async (note: NoteDto) => ({ ...note })),
}));

vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    readTableData: vi.fn(async () => ({ rows: [['a', 'b']], csv_revision: 'revision-1' })),
    listNotes: vi.fn(async () => []),
    noteNeighbors: vi.fn(async () => ({ previous: null, next: null })),
    overlapCandidates: vi.fn(async () => []),
    relatedNotes: vi.fn(async () => []),
    noteEditingFinished: vi.fn(async () => {}),
    noteEmbeddingDetails: vi.fn(async () => null),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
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

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  useStore.setState({
    editorFocusMode: false,
    desktopSidebarCollapsed: false,
    sidebarOpen: false,
    pluginsLoaded: true,
    closeEditor: vi.fn(),
    openEditor: vi.fn(),
  });
});

function headingOf(titleField: HTMLElement) {
  const heading = titleField.closest('.editor-meta');
  expect(heading).toBeTruthy();
  return heading as HTMLElement;
}

describe('Editor heading summary tuck', () => {
  it('keeps an empty summary out of the heading until Details > Add summary', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ summary: '' }));
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    await screen.findByLabelText('Note title');

    expect(screen.queryByLabelText('Note summary')).toBeNull();
    expect(screen.queryByRole('button', { name: /Add summary/ })).toBeNull();

    const summaryField = openTuckedSummaryField();
    await waitFor(() => expect(document.activeElement).toBe(summaryField));
    expect(screen.queryByRole('button', { name: /Add summary/ })).toBeNull();

    fireEvent.change(summaryField, { target: { value: 'Typed summary' } });
    act(() => summaryField.blur());
    expect(screen.getByLabelText<HTMLTextAreaElement>('Note summary').value).toBe('Typed summary');
  });

  it('tucks the field again when it is left empty', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ summary: '' }));
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    await screen.findByLabelText('Note title');
    const summaryField = openTuckedSummaryField();
    await waitFor(() => expect(document.activeElement).toBe(summaryField));

    act(() => summaryField.blur());

    expect(screen.queryByLabelText('Note summary')).toBeNull();
    expect(screen.getByRole('button', { name: /Add summary/ })).toBeTruthy();
  });

  it('shows a non-empty summary in the heading without opening Details', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ summary: 'An existing summary' }));
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);

    expect((await screen.findByLabelText<HTMLTextAreaElement>('Note summary')).value).toBe('An existing summary');
    expect(screen.queryByRole('button', { name: /Add summary/ })).toBeNull();
  });

  it('offers no Add summary in Read mode', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ summary: '' }));
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    await screen.findByLabelText('Note title');
    fireEvent.click(screen.getByRole('button', { name: /Details/ }));

    expect(screen.queryByLabelText('Note summary')).toBeNull();
    expect(screen.queryByRole('button', { name: /Add summary/ })).toBeNull();
  });
});

describe('Editor heading summary state', () => {
  it('shows a non-empty summary read-only in Read mode', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ summary: 'Read this summary' }));
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    const summaryField = await screen.findByLabelText<HTMLTextAreaElement>('Note summary');
    expect(summaryField.value).toBe('Read this summary');
    expect(summaryField.readOnly).toBe(true);
  });

  // fireEvent.click does not move focus in jsdom, so these hide the field with no blur event, as a
  // PIN relock or a mode switch can.
  it('does not bring back an empty field that was hidden mid-edit', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ summary: '' }));
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    await screen.findByLabelText('Note title');
    const summaryField = openTuckedSummaryField();
    await waitFor(() => expect(document.activeElement).toBe(summaryField));

    fireEvent.click(screen.getByRole('tab', { name: /^read$/i }));
    await waitFor(() => expect(screen.queryByLabelText('Note summary')).toBeNull());
    fireEvent.click(screen.getByRole('tab', { name: /^source$/i }));
    await screen.findByRole('button', { name: /Add summary/ });

    expect(screen.queryByLabelText('Note summary')).toBeNull();
    expect(screen.getByRole('button', { name: /Add summary/ })).toBeTruthy();
  });
});

describe('Editor heading summary tuck on a phone', () => {
  beforeEach(() => vi.stubGlobal('innerWidth', 384));
  afterEach(() => vi.unstubAllGlobals());

  function openCompactDetails() {
    fireEvent.click(screen.getByRole('button', { name: 'More editor actions' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Details' }));
    return within(screen.getByRole('region', { name: 'Note details' }));
  }

  it('offers Add summary inside the Details region and forgets an untouched request', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ summary: '' }));
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    await screen.findByRole('button', { name: 'More editor actions' });

    let details = openCompactDetails();
    expect(details.queryByLabelText('Note summary')).toBeNull();
    fireEvent.click(details.getByRole('button', { name: /Add summary/ }));
    await waitFor(() => expect(document.activeElement).toBe(details.getByLabelText('Note summary')));

    fireEvent.click(screen.getByRole('button', { name: 'More editor actions' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Hide details' }));
    details = openCompactDetails();

    expect(details.queryByLabelText('Note summary')).toBeNull();
    expect(details.getByRole('button', { name: /Add summary/ })).toBeTruthy();
  });
});

describe('Editor heading width', () => {
  it('marks a table note heading as wide-bodied', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ id: 'table-a', type: 'table', title: 'Table A', body: '' }));
    render(<Editor noteId="table-a" initialMode="edit" />);

    const heading = headingOf(await screen.findByLabelText('Note title'));
    expect(heading.getAttribute('data-wide-body')).toBe('table');
  });

  it('marks a picture note heading with its own inset kind', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ id: 'picture-a', type: 'picture', title: 'Picture A', body: '' }));
    render(<Editor noteId="picture-a" initialMode="edit" />);

    const heading = headingOf(await screen.findByLabelText('Note title'));
    expect(heading.getAttribute('data-wide-body')).toBe('picture');
  });

  it('keeps a prose note heading on the writing column', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);

    const heading = headingOf(await screen.findByLabelText('Note title'));
    expect(heading.hasAttribute('data-wide-body')).toBe(false);
  });
});
