import { StrictMode } from 'react';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { placementApi } from '../lib/placementApi';
import { useStore } from '../lib/store';
import type { BookConfig, CategoryListing, ClassificationKind, NoteDto } from '../types';
import { UnsortedQueue } from './UnsortedQueue';
import { PLACEMENT_SUGGESTION_RETRY_DELAY_MS } from '../lib/useSpacedNoteRefresh';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));

vi.mock('../lib/api', () => ({
  api: {
    listNotePreviews: vi.fn(),
    sidebarSummary: vi.fn(),
    getBookConfig: vi.fn(),
  },
}));

vi.mock('../lib/placementApi', () => ({
  placementApi: {
    placementSuggestions: vi.fn(),
    insertNoteAfter: vi.fn(),
    addNoteCategory: vi.fn(),
  },
}));

beforeEach(() => {
  vi.mocked(placementApi.placementSuggestions).mockReset();
  vi.mocked(api.getBookConfig).mockReset();
  vi.mocked(api.getBookConfig).mockResolvedValue(bookConfigWithBatchLimit(100));
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  vi.mocked(placementApi.insertNoteAfter).mockReset();
  vi.mocked(placementApi.addNoteCategory).mockReset();
  useStore.setState({
    view: 'unsorted',
    unsortedCount: 0,
    editingNoteId: null,
  });
  vi.mocked(api.listNotePreviews).mockReset();
  vi.mocked(api.sidebarSummary).mockReset();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('UnsortedQueue', () => {
  it('renders the simplified topbar without duplicate creation or lifecycle mode controls', async () => {
    const activeNote = noteDto({ id: 'active-unsorted', title: 'Active Unsorted Note', sorted: false });
    mockNotes({ activeNotes: [activeNote] });

    render(<UnsortedQueue />);

    await waitFor(() => expect(api.listNotePreviews).toHaveBeenCalledWith('active'));
    expect(await screen.findByText('Active Unsorted Note')).toBeTruthy();
    expect(screen.queryByText(/^New Note$/i)).toBeNull();
    expect(screen.queryByText(/Capture a thought/i)).toBeNull();
    expect(screen.queryByRole('button', { name: /^Active$/i })).toBeNull();
    expect(screen.queryByRole('button', { name: /^Archived$/i })).toBeNull();
    expect(screen.queryByRole('button', { name: /^Trash$/i })).toBeNull();
    expect(screen.queryByLabelText('Classification')).toBeNull();
    expect(screen.queryByLabelText('Date field')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /^Filter and sort/ }));
    expect(screen.getByLabelText('Classification')).toBeTruthy();
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('trash');
  });

  it('filters by classification and shows the active filter count', async () => {
    mockNotes({
      activeNotes: [
        noteDto({ id: 'note-kind', title: 'Plain Note', classification: 'note', sorted: false }),
        noteDto({ id: 'quote-kind', title: 'Quote Note', classification: 'quote', sorted: false }),
      ],
    });

    render(<UnsortedQueue />);

    expect(await screen.findByText('Plain Note')).toBeTruthy();
    expect(await screen.findByText('Quote Note')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /^Filter and sort/ }));
    fireEvent.change(screen.getByLabelText('Classification'), { target: { value: 'quote' } });

    expect(screen.queryByText('Plain Note')).toBeNull();
    expect(screen.getByText('Quote Note')).toBeTruthy();
    const options = screen.getByRole('dialog', { name: 'Filter and sort' });
    fireEvent.change(screen.getByLabelText('Classification'), { target: { value: 'idea' } });
    expect(screen.getByText('No notes match this classification.')).toBeTruthy();
    fireEvent.click(within(options).getByRole('button', { name: 'Done' }));
    expect(screen.getByRole('button', { name: 'Filter and sort, 1 active filter' })).toBeTruthy();
  });

  it('selects one note scope at a time', async () => {
    mockNotes({ activeNotes: [] });
    render(<UnsortedQueue />);
    await screen.findByText(/All caught up/);

    const scope = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Note scope' });
    expect(scope.value).toBe('unsorted');
    expect(Array.from(scope.options, (option) => option.text)).toEqual(['Unsorted', 'All notes', 'Uncategorized']);
    fireEvent.change(scope, { target: { value: 'all' } });
    expect(scope.value).toBe('all');
    fireEvent.change(scope, { target: { value: 'uncategorized' } });
    expect(scope.value).toBe('uncategorized');
  });

  it('sorts immediately when either the date field or direction changes', async () => {
    const firstCreated = noteDto({ id: 'first-created', title: 'First created' });
    firstCreated.metadata.dates.created = '2024-01-01T00:00:00Z';
    firstCreated.metadata.dates.updated = '2024-01-04T00:00:00Z';
    const lastCreated = noteDto({ id: 'last-created', title: 'Last created' });
    lastCreated.metadata.dates.created = '2024-01-02T00:00:00Z';
    lastCreated.metadata.dates.updated = '2024-01-03T00:00:00Z';
    mockNotes({ activeNotes: [lastCreated, firstCreated] });
    render(<UnsortedQueue />);
    await screen.findByText('First created');

    const shownTitles = () => screen.getAllByText(/^(First|Last) created$/).map((title) => title.textContent);
    const sortButton = screen.getByRole('button', { name: 'Filter and sort' });
    expect(shownTitles()).toEqual(['First created', 'Last created']);
    fireEvent.click(sortButton);
    expect(screen.getByRole('radio', { name: 'Latest first', checked: true })).toBeTruthy();

    fireEvent.change(screen.getByLabelText('Date field'), { target: { value: 'created' } });
    expect(screen.queryByText(/^Updated /)).toBeNull();
    expect(screen.getAllByText(/^Created /)).toHaveLength(2);
    expect(shownTitles()).toEqual(['Last created', 'First created']);
    fireEvent.click(screen.getByRole('radio', { name: 'Earliest first' }));
    expect(shownTitles()).toEqual(['First created', 'Last created']);
    expect(sortButton.getAttribute('aria-expanded')).toBe('true');
  });

  it('dismisses the options with Done, Escape, or a backdrop press and returns focus', async () => {
    mockNotes({ activeNotes: [] });
    render(<UnsortedQueue />);
    await screen.findByText(/All caught up/);

    const optionsButton = screen.getByRole('button', { name: 'Filter and sort' });
    fireEvent.click(optionsButton);
    expect(document.activeElement).toBe(screen.getByLabelText('Classification'));
    const doneButton = screen.getByRole('button', { name: 'Done' });
    doneButton.focus();
    fireEvent.keyDown(doneButton, { key: 'Tab' });
    expect(document.activeElement).toBe(screen.getByLabelText('Classification'));
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(optionsButton);

    fireEvent.click(optionsButton);
    fireEvent.click(screen.getByRole('dialog').parentElement!);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(optionsButton);

    fireEvent.click(optionsButton);
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(optionsButton);
  });

  it('handles Android Back only for the lifetime of the options sheet', async () => {
    vi.stubGlobal('isTauri', true);
    vi.spyOn(window.navigator, 'userAgent', 'get').mockReturnValue('Android');
    const unregister = vi.fn(async () => {});
    vi.mocked(onBackButtonPress).mockResolvedValueOnce({ plugin: 'app', event: 'back-button', channelId: 1, unregister });
    mockNotes({ activeNotes: [] });
    render(<UnsortedQueue />);
    await screen.findByText(/All caught up/);

    const optionsButton = screen.getByRole('button', { name: 'Filter and sort' });
    expect(onBackButtonPress).not.toHaveBeenCalled();
    await act(async () => { fireEvent.click(optionsButton); });
    const [onBack] = vi.mocked(onBackButtonPress).mock.calls[0];
    act(() => onBack({ canGoBack: false }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(optionsButton);
    expect(unregister).toHaveBeenCalledOnce();
  });

  it('matches the displayed calendar date to the sort field and keeps undated notes last', async () => {
    const undated = noteDto({ id: 'undated', title: 'Undated' });
    const earlier = noteDto({ id: 'earlier', title: 'Earlier' });
    earlier.metadata.dates.due = { date: '2024-02-15' };
    const later = noteDto({ id: 'later', title: 'Later' });
    later.metadata.dates.due = { date: '2024-02-20' };
    mockNotes({ activeNotes: [undated, earlier, later] });
    render(<UnsortedQueue />);
    await screen.findByText('Earlier');

    fireEvent.click(screen.getByRole('button', { name: 'Filter and sort' }));
    fireEvent.change(screen.getByLabelText('Date field'), { target: { value: 'due' } });
    const rows = () => screen.getAllByText(/^(Earlier|Later|Undated)$/).map((title) => title.textContent);
    expect(rows()).toEqual(['Later', 'Earlier', 'Undated']);
    const calendarDate = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeZone: 'UTC' });
    expect(screen.getByText(`Due ${calendarDate.format(new Date('2024-02-15'))}`).getAttribute('datetime')).toBe('2024-02-15');
    expect(screen.getAllByText(/^Due /)).toHaveLength(2);

    fireEvent.click(screen.getByRole('radio', { name: 'Earliest first' }));
    expect(rows()).toEqual(['Earlier', 'Later', 'Undated']);
  });

  it('shows one preview per row and keeps locked content out of the list', async () => {
    const summary = { ...noteDto({ id: 'summary', title: 'Summarized' }), summary: 'Summary text', body: 'Unshown body' };
    const body = { ...noteDto({ id: 'body', title: 'Body only' }), body: 'Body preview' };
    const locked = {
      ...noteDto({ id: 'locked', title: 'New Note' }),
      summary: 'Sensitive summary',
      body: 'Sensitive body',
      pin_locked: true,
    };
    mockNotes({ activeNotes: [summary, body, locked] });
    render(<UnsortedQueue />);

    await screen.findByRole('button', { name: 'Summarized' });
    expect(screen.getByText('Summary text')).toBeTruthy();
    expect(screen.getByText('Body preview')).toBeTruthy();
    expect(screen.getByText('Locked')).toBeTruthy();
    expect(screen.queryByText('Unshown body')).toBeNull();
    expect(screen.queryByText(/Sensitive/)).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Summarized' }));
    expect(useStore.getState().editingNoteId).toBe('summary');
  });

  it('includes archived notes in all Notebox modes without requesting trash', async () => {
    const activeSortedNote = noteDto({
      id: 'active-sorted',
      title: 'Active Sorted Note',
      sorted: true,
      categories: ['projects'],
    });
    const archivedUnsortedNote = noteDto({
      id: 'archived-unsorted',
      title: 'Archived Unsorted Note',
      sorted: false,
      archived: true,
      categories: [],
    });
    mockNotes({
      activeNotes: [activeSortedNote],
      archivedNotes: [archivedUnsortedNote],
    });

    render(<UnsortedQueue />);

    expect(await screen.findByText('All caught up! Every note has been organized.')).toBeTruthy();
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('archived');

    fireEvent.click(screen.getByRole('button', { name: /^Filter and sort/ }));
    fireEvent.click(screen.getByLabelText('Include archived'));

    await waitFor(() => expect(api.listNotePreviews).toHaveBeenCalledWith('archived'));
    expect(screen.getByText('Archived Unsorted Note')).toBeTruthy();
    expect(within(screen.getByText('Archived Unsorted Note').closest('.uq-card')!).getByText('Archived')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    fireEvent.change(screen.getByLabelText('Note scope'), { target: { value: 'all' } });
    expect(screen.getByText('Active Sorted Note')).toBeTruthy();
    expect(screen.getByText('Archived Unsorted Note')).toBeTruthy();

    fireEvent.change(screen.getByLabelText('Note scope'), { target: { value: 'uncategorized' } });
    expect(screen.queryByText('Active Sorted Note')).toBeNull();
    expect(screen.getByText('Archived Unsorted Note')).toBeTruthy();
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('trash');
  });

  it('includes hidden notes when Include private is toggled in the options dialog', async () => {
    const privateNote = noteDto({ id: 'private-note', title: 'Private Note', sorted: false, hidden: true });
    mockNotes({ activeNotes: [], privateNotes: [privateNote] });

    render(<UnsortedQueue />);

    await waitFor(() => expect(api.listNotePreviews).toHaveBeenCalledWith('active'));
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('hidden');
    expect(screen.queryByText('Private Note')).toBeNull();

    const filterButton = screen.getByRole('button', { name: 'Filter and sort' });
    fireEvent.click(filterButton);
    const includePrivate = screen.getByLabelText('Include private');
    includePrivate.focus();
    fireEvent.click(includePrivate);
    expect(screen.getByText('Loading…')).toBeTruthy();
    expect(document.activeElement).toBe(includePrivate);
    expect(filterButton.getAttribute('aria-expanded')).toBe('true');

    await waitFor(() => expect(api.listNotePreviews).toHaveBeenCalledWith('hidden'));
    expect(await screen.findByText('Private Note')).toBeTruthy();
    expect(within(screen.getByText('Private Note').closest('.uq-card')!).getByText('Private')).toBeTruthy();

    expect(filterButton.getAttribute('aria-label')).toBe('Filter and sort, 1 active filter');
  });

  it('keeps the latest refresh when StrictMode double-runs the mount effect and the first response resolves last', async () => {
    // StrictMode mounts the effect twice, so two refreshes are in flight; the first
    // one's response must not overwrite the second's once it finally arrives.
    const pendingActiveResolvers: Array<(notes: NoteDto[]) => void> = [];
    vi.mocked(api.listNotePreviews).mockImplementation((visibility) => (
      visibility === 'active'
        ? new Promise<NoteDto[]>((resolve) => { pendingActiveResolvers.push(resolve); })
        : Promise.resolve([])
    ));
    const staleNote = noteDto({ id: 'stale-note', title: 'Stale Note', sorted: false });
    const freshNote = noteDto({ id: 'fresh-note', title: 'Fresh Note', sorted: false });

    render(<StrictMode><UnsortedQueue /></StrictMode>);
    await waitFor(() => expect(pendingActiveResolvers).toHaveLength(2));

    await act(async () => { pendingActiveResolvers[1]([freshNote]); });
    expect(await screen.findByText('Fresh Note')).toBeTruthy();

    await act(async () => { pendingActiveResolvers[0]([staleNote]); });
    expect(screen.getByText('Fresh Note')).toBeTruthy();
    expect(screen.queryByText('Stale Note')).toBeNull();
  });
});

describe('UnsortedQueue placement suggestions', () => {
  it('loads suggestions for the visible unsorted cards in one call and accepts one in one click', async () => {
    const capture = noteDto({ id: 'capture', title: 'Capture', sorted: false });
    const other = noteDto({ id: 'other', title: 'Other', sorted: false });
    const alreadySorted = noteDto({ id: 'sorted', title: 'Sorted', sorted: true });
    mockNotes({ activeNotes: [capture, other, alreadySorted] });
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([
      {
        note_id: 'capture',
        anchors: [{
          note_id: 'anchor', title: '', summary: '', body_first_line: 'Fix the sink trap',
          chapter_path: ['House', 'Plumbing'], similarity: 0.8,
        }],
        category: { name: 'plumbing', heading: 'Plumbing', similarity: 0.7 },
      },
      { note_id: 'other', anchors: [], category: null },
    ]);
    vi.mocked(placementApi.insertNoteAfter).mockResolvedValue({
      note: { ...capture, sorted: true }, repositioned_note_ids: [], warnings: [],
    });
    vi.mocked(placementApi.addNoteCategory).mockResolvedValue({
      ...capture, sorted: true, categories: ['plumbing'],
    });

    render(<UnsortedQueue />);

    expect(await screen.findByText(
      'Suggested: after Fix the sink trap · House › Plumbing · category Plumbing',
    )).toBeTruthy();
    expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(1);
    expect(placementApi.placementSuggestions).toHaveBeenCalledWith(['capture', 'other']);
    // The badge count comes from the active list (sorted notes excluded), with no second scan.
    expect(useStore.getState().unsortedCount).toBe(2);

    const plumbing: CategoryListing = { name: 'plumbing', long_name: 'Plumbing', heading_level: 2, hidden_in_lists: false };
    vi.mocked(api.sidebarSummary).mockResolvedValue({ categories: [plumbing], unsorted_note_count: 1, category_note_counts: {} });
    const accept = screen.getByRole('button', { name: 'Accept' });
    expect(accept.closest('.uq-card')).toBeNull();
    fireEvent.click(accept);

    await waitFor(() => expect(screen.queryByText('Capture')).toBeNull());
    expect(placementApi.insertNoteAfter).toHaveBeenCalledWith('capture', 'anchor', 'new_paragraph', true);
    expect(placementApi.addNoteCategory).toHaveBeenCalledWith('capture', 'plumbing');
    expect(useStore.getState().editingNoteId).toBeNull();
    // The accept may add a category, so the whole sidebar (count and categories) is refreshed.
    await waitFor(() => expect(useStore.getState().unsortedCount).toBe(1));
    expect(useStore.getState().categories.map((category) => category.name)).toEqual(['plumbing']);
  });
});

describe('UnsortedQueue placement accept failures', () => {
  it('reports a saved placement even when adding the category fails', async () => {
    const capture = noteDto({ id: 'capture', title: 'Capture', sorted: false });
    mockNotes({ activeNotes: [capture] });
    vi.mocked(placementApi.placementSuggestions).mockResolvedValue([{
      note_id: 'capture',
      anchors: [{
        note_id: 'anchor', title: 'Sink', summary: '', body_first_line: '', chapter_path: [], similarity: 0.8,
      }],
      category: { name: 'plumbing', heading: 'Plumbing', similarity: 0.7 },
    }]);
    vi.mocked(placementApi.insertNoteAfter).mockResolvedValue({
      note: { ...capture, sorted: true }, repositioned_note_ids: [], warnings: [],
    });
    vi.mocked(placementApi.addNoteCategory).mockRejectedValue('disk full');

    render(<UnsortedQueue />);
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));

    expect(await screen.findByText('Placed, but #plumbing could not be added: disk full')).toBeTruthy();
    expect(screen.queryByText('Capture')).toBeNull();
  });

  it('splits requests into pages within the book\'s batch limit', async () => {
    vi.mocked(api.getBookConfig).mockResolvedValue(bookConfigWithBatchLimit(1));
    const first = noteDto({ id: 'first', title: 'First', sorted: false });
    const second = noteDto({ id: 'second', title: 'Second', sorted: false });
    mockNotes({ activeNotes: [first, second] });

    render(<UnsortedQueue />);

    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(2));
    const requestedPages = vi.mocked(placementApi.placementSuggestions).mock.calls.map(([ids]) => ids);
    expect(requestedPages.sort()).toEqual([['first'], ['second']]);
  });

  it('retries a failed suggestions page once after a delay', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const capture = noteDto({ id: 'capture', title: 'Capture', sorted: false });
      mockNotes({ activeNotes: [capture] });
      vi.mocked(placementApi.placementSuggestions)
        .mockRejectedValueOnce('busy')
        .mockResolvedValueOnce([{ note_id: 'capture', anchors: [], category: { name: 'p', heading: 'Plumbing', similarity: 0.7 } }]);

      render(<UnsortedQueue />);
      await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(1));
      await act(async () => { vi.advanceTimersByTime(PLACEMENT_SUGGESTION_RETRY_DELAY_MS); });

      expect(await screen.findByText('Suggested: category Plumbing')).toBeTruthy();
      expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });
});

function bookConfigWithBatchLimit(limit: number): BookConfig {
  return { placement: { suggestion_batch_note_limit: limit } } as BookConfig;
}

function mockNotes({
  activeNotes,
  archivedNotes = [],
  privateNotes = [],
}: {
  activeNotes: NoteDto[];
  archivedNotes?: NoteDto[];
  privateNotes?: NoteDto[];
}) {
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (
    visibility === 'archived' ? archivedNotes : visibility === 'hidden' ? privateNotes : activeNotes
  ));
}

function noteDto({
  id,
  title,
  classification = 'note',
  sorted = false,
  archived = false,
  hidden = false,
  categories = [],
}: {
  id: string;
  title: string;
  classification?: ClassificationKind;
  sorted?: boolean;
  archived?: boolean;
  hidden?: boolean;
  categories?: string[];
}): NoteDto {
  return {
    id,
    type: 'note',
    title,
    summary: '',
    body: '',
    categories,
    sorted,
    metadata: {
      classification: {
        kind: classification,
        basis: 'none',
        checkability: 'none',
        stability: 'evolving',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: {
        created: '2024-01-01T00:00:00Z',
        updated: '2024-01-02T00:00:00Z',
      },
      authorship: {},
      lifecycle: { ...(archived ? { archived: true } : {}), ...(hidden ? { hidden: true } : {}) },
      packs: {},
      kanban: {},
    },
  };
}
