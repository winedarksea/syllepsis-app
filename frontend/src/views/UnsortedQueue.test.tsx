import { StrictMode } from 'react';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { placementApi } from '../lib/placementApi';
import { useStore } from '../lib/store';
import type { BookConfig, BookInfo, NoteDto } from '../types';
import { UnsortedQueue } from './UnsortedQueue';
import { PLACEMENT_SUGGESTION_RETRY_DELAY_MS } from '../lib/useSpacedNoteRefresh';
import { memoryLocalStorage, noteboxNoteFixture as noteDto } from './noteboxTestFixtures';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));

vi.mock('../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(),
    importBatches: vi.fn(async () => []),
    sidebarSummary: vi.fn(),
    getBookConfig: vi.fn(),
    createNote: vi.fn(),
  },
}));

vi.mock('../lib/placementApi', () => ({
  placementApi: {
    placementSuggestions: vi.fn(),
    addNoteCategory: vi.fn(),
  },
}));

beforeEach(() => {
  vi.stubGlobal('localStorage', memoryLocalStorage());
  vi.mocked(placementApi.placementSuggestions).mockReset();
  vi.mocked(api.getBookConfig).mockReset();
  vi.mocked(api.getBookConfig).mockResolvedValue(bookConfigWithBatchLimit(100));
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  useStore.setState({ view: 'unsorted', unsortedCount: 0, editingNoteId: null, book: null });
  vi.mocked(api.listNotePreviews).mockReset();
  vi.mocked(api.sidebarSummary).mockReset();
  vi.mocked(api.createNote).mockReset();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const shownDates = () => Array.from(document.querySelectorAll('.list-row__heading-date'), (date) => date.textContent);
const shownTitles = () => Array.from(document.querySelectorAll('.list-row__title'), (title) => title.textContent);

function openFilters() {
  fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
}

function chooseScope(scopeLabel: string) {
  fireEvent.click(screen.getByRole('button', { name: /^Showing:/ }));
  fireEvent.click(screen.getByRole('menuitemradio', { name: scopeLabel }));
}

function chooseSort(fieldOrDirection: string) {
  fireEvent.click(screen.getByRole('button', { name: /^Sorted by/ }));
  fireEvent.click(screen.getByRole('menuitemradio', { name: fieldOrDirection }));
}

describe('UnsortedQueue header', () => {
  it('shows New note, the scope with its count, the sort control and Filters; sort is not in the dialog', async () => {
    mockNotes({ activeNotes: [noteDto({ id: 'a', title: 'Active note' }), noteDto({ id: 'b', title: 'Other note' })] });
    render(<UnsortedQueue />);

    expect(await screen.findByText('Active note')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'New note' }).getAttribute('title')).toMatch(/^New note \(.+N\)$/);
    expect(screen.getByRole('button', { name: 'Showing: Recent, 2 notes' }).textContent).toContain('Recent2');
    expect(screen.getByRole('button', { name: 'Sorted by updated, latest first' })).toBeTruthy();
    openFilters();
    const filters = screen.getByRole('dialog', { name: 'Filters' });
    expect(within(filters).getByLabelText('Classification')).toBeTruthy();
    expect(within(filters).queryByLabelText('Date field')).toBeNull();
    expect(within(filters).queryByRole('radio')).toBeNull();
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('trash');
  });

  it('creates exactly one note when New note is double clicked', async () => {
    mockNotes({ activeNotes: [noteDto({ id: 'existing', title: 'Existing' })] });
    let finishCreate: (note: NoteDto) => void = () => {};
    vi.mocked(api.createNote).mockImplementation(() => new Promise((resolve) => { finishCreate = resolve; }));
    render(<UnsortedQueue />);
    await screen.findByText('Existing');

    const newNote = screen.getByRole('button', { name: 'New note' });
    fireEvent.click(newNote);
    fireEvent.click(newNote);
    await waitFor(() => expect(api.createNote).toHaveBeenCalledTimes(1));
    await act(async () => { finishCreate(noteDto({ id: 'created', title: '' })); });
    expect(api.createNote).toHaveBeenCalledTimes(1);
    expect(useStore.getState().editingNoteId).toBe('created');
  });

  it('starts on Recent, switches scope from the scope menu and remembers it per book', async () => {
    useStore.setState({ book: { path: '/books/scoped' } as BookInfo });
    mockNotes({ activeNotes: [noteDto({ id: 'placed', title: 'Placed note', sorted: true, categories: ['house'] })] });
    const view = render(<UnsortedQueue />);
    expect(await screen.findByText('Placed note')).toBeTruthy();
    // Recent says where each row stands; an in-book row offers no placement.
    expect(screen.getByText('In book')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Place .* in book…/ })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Showing: Recent, 1 note' }));
    expect(screen.getAllByRole('menuitemradio')).toHaveLength(3);
    ['Recent', 'To place', 'Uncategorized'].forEach((name) => expect(screen.getByRole('menuitemradio', { name })).toBeTruthy());
    expect(screen.getByRole('menuitemradio', { name: 'Recent', checked: true })).toBeTruthy();
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'To place' }));
    expect(screen.getByText(/All caught up/)).toBeTruthy();

    view.unmount();
    render(<UnsortedQueue />);
    expect(await screen.findByText(/All caught up/)).toBeTruthy();
    expect(screen.getByRole('button', { name: /^Showing: To place/ })).toBeTruthy();
    // Another book has its own scope, starting on Recent.
    cleanup();
    useStore.setState({ book: { path: '/books/other' } as BookInfo });
    render(<UnsortedQueue />);
    expect(await screen.findByText('Placed note')).toBeTruthy();
  });

  it('dismisses the filters with Done, Escape, or a backdrop press and returns focus', async () => {
    mockNotes({ activeNotes: [] });
    render(<UnsortedQueue />);
    await screen.findByText('Write your first note');

    const filtersButton = screen.getByRole('button', { name: 'Filters' });
    fireEvent.click(filtersButton);
    expect(document.activeElement).toBe(screen.getByLabelText('Classification'));
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(filtersButton);

    fireEvent.click(filtersButton);
    fireEvent.click(screen.getByRole('dialog').parentElement!);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(filtersButton);

    fireEvent.click(filtersButton);
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(filtersButton);
  });

  it('handles Android Back only for the lifetime of the filters sheet', async () => {
    vi.stubGlobal('isTauri', true);
    vi.spyOn(window.navigator, 'userAgent', 'get').mockReturnValue('Android');
    const unregister = vi.fn(async () => {});
    vi.mocked(onBackButtonPress).mockResolvedValue({ plugin: 'app', event: 'back-button', channelId: 1, unregister });
    mockNotes({ activeNotes: [] });
    render(<UnsortedQueue />);
    await screen.findByText('Write your first note');

    const filtersButton = screen.getByRole('button', { name: 'Filters' });
    vi.mocked(onBackButtonPress).mockClear();
    await act(async () => { fireEvent.click(filtersButton); });
    const [onBack] = vi.mocked(onBackButtonPress).mock.calls[0];
    act(() => onBack({ canGoBack: false }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(filtersButton);
    expect(unregister).toHaveBeenCalled();
  });
});

describe('UnsortedQueue sorting', () => {
  it('sorts from the header menu and keeps the order across a remount', async () => {
    const firstCreated = noteDto({ id: 'first-created', title: 'First created' });
    firstCreated.metadata.dates.created = '2024-01-01T00:00:00Z';
    firstCreated.metadata.dates.updated = '2024-01-04T00:00:00Z';
    const lastCreated = noteDto({ id: 'last-created', title: 'Last created' });
    lastCreated.metadata.dates.created = '2024-01-02T00:00:00Z';
    lastCreated.metadata.dates.updated = '2024-01-03T00:00:00Z';
    mockNotes({ activeNotes: [lastCreated, firstCreated] });
    const view = render(<UnsortedQueue />);
    await screen.findByText('First created');
    expect(shownTitles()).toEqual(['First created', 'Last created']);

    chooseSort('Created');
    expect(shownTitles()).toEqual(['Last created', 'First created']);
    expect(shownDates()).toEqual([expect.stringMatching(/^Created /), expect.stringMatching(/^Created /)]);
    chooseSort('Earliest first');
    expect(shownTitles()).toEqual(['First created', 'Last created']);

    view.unmount();
    render(<UnsortedQueue />);
    await screen.findByText('First created');
    expect(screen.getByRole('button', { name: 'Sorted by created, earliest first' })).toBeTruthy();
    expect(shownTitles()).toEqual(['First created', 'Last created']);
  });

  it('shows the due date as a whole fact, once, when sorted by it and keeps undated notes last', async () => {
    const undated = noteDto({ id: 'undated', title: 'Undated' });
    const earlier = noteDto({ id: 'earlier', title: 'Earlier' });
    earlier.metadata.dates.due = { date: '2024-02-15' };
    const later = noteDto({ id: 'later', title: 'Later' });
    later.metadata.dates.due = { date: '2024-02-20' };
    mockNotes({ activeNotes: [undated, earlier, later] });
    render(<UnsortedQueue />);
    await screen.findByText('Earlier');

    chooseSort('Due');
    expect(shownTitles()).toEqual(['Later', 'Earlier', 'Undated']);
    const calendarDate = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeZone: 'UTC' });
    const dueDate = screen.getByText(`Due ${calendarDate.format(new Date('2024-02-15'))}`);
    expect(dueDate.getAttribute('datetime')).toBe('2024-02-15');
    expect(dueDate.closest('.list-row__facts')).toBeTruthy();
    expect(shownDates()).toEqual([]);

    chooseSort('Earliest first');
    expect(shownTitles()).toEqual(['Earlier', 'Later', 'Undated']);
  });
});

describe('UnsortedQueue filters and empty states', () => {
  it('says to write a first note when there are no notes', async () => {
    mockNotes({ activeNotes: [] });
    render(<UnsortedQueue />);
    expect(await screen.findByText('Write your first note')).toBeTruthy();
    expect(screen.getAllByRole('button', { name: 'New note' })).toHaveLength(2);
  });

  it('says all caught up in To place when every note is in the book or kept as reference', async () => {
    const reference = noteDto({ id: 'reference', title: 'Reference' });
    reference.metadata.lifecycle = { reference_only: true };
    mockNotes({ activeNotes: [noteDto({ id: 'placed', title: 'Placed', sorted: true }), reference] });
    render(<UnsortedQueue />);
    await screen.findByText('Placed');
    chooseScope('To place');
    expect(screen.getByText('All caught up — nothing is waiting for a place in the book')).toBeTruthy();
    expect(useStore.getState().unsortedCount).toBe(0);
  });

  it('filters by classification, counts the filter, and resets from the empty state', async () => {
    mockNotes({
      activeNotes: [
        noteDto({ id: 'note-kind', title: 'Plain Note', classification: 'note' }),
        noteDto({ id: 'quote-kind', title: 'Quote Note', classification: 'quote' }),
      ],
    });
    render(<UnsortedQueue />);
    await screen.findByText('Quote Note');

    openFilters();
    fireEvent.change(screen.getByLabelText('Classification'), { target: { value: 'quote' } });
    expect(screen.queryByText('Plain Note')).toBeNull();
    expect(screen.getByText('Quote Note')).toBeTruthy();
    fireEvent.change(screen.getByLabelText('Classification'), { target: { value: 'idea' } });
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    expect(screen.getByText('No notes match these filters')).toBeTruthy();
    expect(screen.getByRole('button', { name: /Filters \(1\)/ })).toBeTruthy();
    const reset = screen.getByRole('button', { name: 'Reset filters' });
    expect(reset.className).not.toContain('btn--primary');
    fireEvent.click(reset);
    expect(shownTitles()).toEqual(expect.arrayContaining(['Plain Note', 'Quote Note']));
    expect(screen.getByRole('button', { name: 'Filters' })).toBeTruthy();
  });

  it('shows one preview per row and keeps locked content out of the list', async () => {
    const summary = { ...noteDto({ id: 'summary', title: 'Summarized' }), summary: 'Summary text', body: 'Unshown body' };
    const body = { ...noteDto({ id: 'body', title: 'Body only' }), body: 'Body preview' };
    const locked = {
      ...noteDto({ id: 'locked', title: 'Locked note' }), summary: 'Sensitive summary', body: 'Sensitive body', pin_locked: true,
    };
    mockNotes({ activeNotes: [summary, body, locked] });
    render(<UnsortedQueue />);

    await screen.findByRole('button', { name: 'Summarized' });
    expect(screen.getByText('Summary text')).toBeTruthy();
    expect(screen.getByText('Body preview')).toBeTruthy();
    expect(screen.getByText('Locked · enter PIN to view')).toBeTruthy();
    expect(screen.queryByText('Unshown body')).toBeNull();
    expect(screen.queryByText(/Sensitive/)).toBeNull();
    // A locked note cannot be placed from the list.
    expect(within(screen.getByText('Locked note').closest('li')!).queryByRole('button', { name: /Place/ })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Summarized' }));
    expect(useStore.getState().editingNoteId).toBe('summary');
  });

  it('includes archived notes in every scope when asked, without requesting trash', async () => {
    mockNotes({
      activeNotes: [noteDto({ id: 'active-sorted', title: 'Active Sorted Note', sorted: true, categories: ['projects'] })],
      archivedNotes: [noteDto({ id: 'archived-unsorted', title: 'Archived Unsorted Note', archived: true })],
    });
    render(<UnsortedQueue />);

    await screen.findByText('Active Sorted Note');
    chooseScope('To place');
    expect(screen.getByText(/All caught up/)).toBeTruthy();
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('archived');
    openFilters();
    fireEvent.click(screen.getByLabelText('Include archived'));
    await waitFor(() => expect(api.listNotePreviews).toHaveBeenCalledWith('archived'));
    const archivedRow = (await screen.findByText('Archived Unsorted Note')).closest('li')!;
    expect(within(archivedRow).getByText('Archived')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    chooseScope('Recent');
    expect(screen.getByText('Active Sorted Note')).toBeTruthy();
    expect(screen.getByText('Archived Unsorted Note')).toBeTruthy();

    chooseScope('Uncategorized');
    expect(screen.queryByText('Active Sorted Note')).toBeNull();
    expect(screen.getByText('Archived Unsorted Note')).toBeTruthy();
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('trash');
  });

  it('includes private notes when Include private is toggled', async () => {
    mockNotes({ activeNotes: [], privateNotes: [noteDto({ id: 'private-note', title: 'Private Note', hidden: true })] });
    render(<UnsortedQueue />);
    await screen.findByText('Write your first note');
    expect(api.listNotePreviews).not.toHaveBeenCalledWith('hidden');

    const filtersButton = screen.getByRole('button', { name: 'Filters' });
    fireEvent.click(filtersButton);
    const includePrivate = screen.getByLabelText('Include private');
    includePrivate.focus();
    fireEvent.click(includePrivate);
    expect(screen.getByText('Loading…')).toBeTruthy();
    expect(document.activeElement).toBe(includePrivate);

    const privateRow = (await screen.findByText('Private Note')).closest('li')!;
    expect(within(privateRow).getByText('Private')).toBeTruthy();
    expect(filtersButton.getAttribute('aria-label')).toBe('Filters (1)');
    expect(filtersButton.querySelector('.filters-button__badge')?.textContent).toBe('1');
  });

  it('keeps the latest refresh when StrictMode double-runs the mount effect and the first response resolves last', async () => {
    const pendingActiveResolvers: Array<(notes: NoteDto[]) => void> = [];
    vi.mocked(api.listNotePreviews).mockImplementation((visibility) => (
      visibility === 'active'
        ? new Promise<NoteDto[]>((resolve) => { pendingActiveResolvers.push(resolve); })
        : Promise.resolve([])
    ));
    render(<StrictMode><UnsortedQueue /></StrictMode>);
    await waitFor(() => expect(pendingActiveResolvers).toHaveLength(2));

    await act(async () => { pendingActiveResolvers[1]([noteDto({ id: 'fresh-note', title: 'Fresh Note' })]); });
    expect(await screen.findByText('Fresh Note')).toBeTruthy();
    await act(async () => { pendingActiveResolvers[0]([noteDto({ id: 'stale-note', title: 'Stale Note' })]); });
    expect(screen.getByText('Fresh Note')).toBeTruthy();
    expect(screen.queryByText('Stale Note')).toBeNull();
  });
});

describe('UnsortedQueue placement suggestion requests', () => {
  it('asks for the visible not-in-book rows in one call', async () => {
    mockNotes({
      activeNotes: [
        noteDto({ id: 'capture', title: 'Capture' }),
        noteDto({ id: 'other', title: 'Other' }),
        noteDto({ id: 'sorted', title: 'Sorted', sorted: true }),
      ],
    });
    render(<UnsortedQueue />);
    await screen.findByText('Capture');
    chooseScope('To place');
    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(1));
    expect([...vi.mocked(placementApi.placementSuggestions).mock.calls[0][0]].sort()).toEqual(['capture', 'other']);
    // The badge count comes from the active list (in-book notes excluded), with no second scan.
    expect(useStore.getState().unsortedCount).toBe(2);
  });

  it.each(['Recent', 'Uncategorized'])('requests nothing in %s', async (scopeLabel) => {
    mockNotes({ activeNotes: [noteDto({ id: 'capture', title: 'Capture' })] });
    render(<UnsortedQueue />);
    await screen.findByText('Capture');
    chooseScope(scopeLabel);
    await waitFor(() => expect(api.getBookConfig).toHaveBeenCalled());
    await act(async () => { await new Promise((resolve) => { setTimeout(resolve, 0); }); });
    expect(placementApi.placementSuggestions).not.toHaveBeenCalled();
  });

  it('splits requests into pages within the book\'s batch limit', async () => {
    vi.mocked(api.getBookConfig).mockResolvedValue(bookConfigWithBatchLimit(1));
    mockNotes({ activeNotes: [noteDto({ id: 'first', title: 'First' }), noteDto({ id: 'second', title: 'Second' })] });
    render(<UnsortedQueue />);
    await screen.findByText('First');
    chooseScope('To place');

    await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(2));
    const requestedPages = vi.mocked(placementApi.placementSuggestions).mock.calls.map(([ids]) => ids);
    expect(requestedPages.sort()).toEqual([['first'], ['second']]);
  });

  it('retries a failed suggestions page once after a delay', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      mockNotes({ activeNotes: [noteDto({ id: 'capture', title: 'Capture' })] });
      vi.mocked(placementApi.placementSuggestions)
        .mockRejectedValueOnce('busy')
        .mockResolvedValueOnce([{ note_id: 'capture', anchors: [], category: { name: 'p', heading: 'Plumbing', similarity: 0.7 } }]);

      render(<UnsortedQueue />);
      await screen.findByText('Capture');
      chooseScope('To place');
      await waitFor(() => expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(1));
      await act(async () => { vi.advanceTimersByTime(PLACEMENT_SUGGESTION_RETRY_DELAY_MS); });

      expect(await screen.findByText('Plumbing')).toBeTruthy();
      expect(screen.getByRole('button', { name: 'Add category Plumbing to Capture' })).toBeTruthy();
      expect(placementApi.placementSuggestions).toHaveBeenCalledTimes(2);

      // The answer is kept for To place, but no other scope shows it.
      chooseScope('Recent');
      expect(screen.queryByText('Plumbing')).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });
});

function bookConfigWithBatchLimit(limit: number): BookConfig {
  return { placement: { suggestion_batch_note_limit: limit } } as BookConfig;
}

function mockNotes({
  activeNotes, archivedNotes = [], privateNotes = [],
}: { activeNotes: NoteDto[]; archivedNotes?: NoteDto[]; privateNotes?: NoteDto[] }) {
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (
    visibility === 'archived' ? archivedNotes : visibility === 'hidden' ? privateNotes : activeNotes
  ));
}
