// Sources in the Notebox: a source note's row carries its badge ("Chen et al. · PDF · pp. 12–13")
// beside the open button; pressing it lists only that source's notes with a removable chip; the
// Filters sheet separates sources from the writer's own notes.

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { dropHeldListView } from '../../lib/heldListViewStore';
import { placementApi } from '../../lib/placementApi';
import { useStore } from '../../lib/store';
import type { BookConfig, BookInfo, NoteDto, SourceOrigin } from '../../types';
import { memoryLocalStorage, noteboxNoteFixture } from '../noteboxTestFixtures';
import { UnsortedQueue } from '../UnsortedQueue';
import { activeNoteboxFilterCount, DEFAULT_NOTEBOX_FILTERS } from '../noteboxOptions';
import { noteMatchesNoteboxProvenance } from './noteboxProvenanceFilter';
import { shownNoteSourceOf } from '../../lib/noteSource';
import { resetNoteboxSourceFilterRequestForTests, showNotesFromSource } from './noteboxSourceFilterRequest';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(),
    sidebarSummary: vi.fn(async () => ({ categories: [], unsorted_note_count: 0, category_note_counts: {} })),
    getBookConfig: vi.fn(),
    importBatches: vi.fn(async () => []),
  },
}));
vi.mock('../../lib/placementApi', () => ({
  placementApi: { placementSuggestions: vi.fn(), bulkAddNoteCategory: vi.fn(), placeNote: vi.fn() },
}));

const CHEN: SourceOrigin = { source_id: '01jf3k6w0000000000000000cd', title: 'Chen et al.', kind: 'pdf', page_start: 12, page_end: 13 };
const OKAFOR: SourceOrigin = { source_id: '01jf3k6w0000000000000000ef', title: 'Okafor', kind: 'pdf', page_start: 3, page_end: 3 };

const activeNotes: NoteDto[] = [
  noteboxNoteFixture({ id: 'mine', title: 'My idea' }),
  noteboxNoteFixture({ id: 'chen-1', title: 'Chen on angles', source: CHEN }),
  noteboxNoteFixture({ id: 'okafor-1', title: 'Okafor on echoes', source: OKAFOR }),
];

const archivedChenNote = noteboxNoteFixture({ id: 'chen-archived', title: 'Chen on corners', source: CHEN, archived: true });

const shownTitles = () => screen.queryAllByText(/./, { selector: '.list-row__title' }).map((title) => title.textContent);

beforeEach(() => {
  dropHeldListView();
  resetNoteboxSourceFilterRequestForTests();
  vi.stubGlobal('localStorage', memoryLocalStorage());
  vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => {
    if (visibility === 'active') return activeNotes;
    return visibility === 'archived' ? [archivedChenNote] : [];
  });
  vi.mocked(api.getBookConfig).mockResolvedValue({ placement: { suggestion_batch_note_limit: 100 } } as BookConfig);
  vi.mocked(placementApi.placementSuggestions).mockResolvedValue([]);
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo, editingNoteId: null, categories: [] });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

describe('Notebox sources', () => {
  it('lists only a source\'s notes when its row badge is pressed, until the chip is removed', async () => {
    render(<UnsortedQueue />);
    await screen.findByText('Chen on angles');
    const chenRow = screen.getByText('Chen on angles', { selector: '.list-row__title' }).closest('li')!;
    const badge = within(chenRow).getByRole('button', { name: /^Source: Chen et al\. · PDF · pp\. 12–13/ });
    // A sibling of the open button, never inside it.
    expect(badge.closest('.list-row__body')).toBeNull();

    fireEvent.click(badge);
    // Everything from the source, archived notes included.
    await waitFor(() => expect(shownTitles().sort()).toEqual(['Chen on angles', 'Chen on corners']));
    const chip = screen.getByRole('button', { name: 'Remove filter: notes from Chen et al.' });

    // Leaving the listing puts the archived setting back, so the archived note goes again.
    fireEvent.click(chip);
    await waitFor(() => expect(shownTitles()).toHaveLength(3));
    expect(shownTitles()).not.toContain('Chen on corners');
  });

  it('applies a request made from another view when the Notebox mounts', async () => {
    showNotesFromSource(OKAFOR);
    render(<UnsortedQueue />);
    await waitFor(() => expect(shownTitles()).toEqual(['Okafor on echoes']));
    // The source and the archived notes it turned on.
    expect(screen.getByRole('button', { name: /^Filters \(2\)/ })).toBeTruthy();
  });

  it('shows no source badge on a PIN-locked source note', async () => {
    const lockedChen = { ...noteboxNoteFixture({ id: 'chen-locked', title: 'Sealed excerpt', source: CHEN }), pin_locked: true };
    vi.mocked(api.listNotePreviews).mockImplementation(async (visibility) => (visibility === 'active' ? [lockedChen] : []));
    render(<UnsortedQueue />);
    await screen.findByText('Sealed excerpt');
    expect(screen.queryByRole('button', { name: /^Source:/ })).toBeNull();
  });

  it('My notes leaves a source listing; Sources keeps it', async () => {
    showNotesFromSource(OKAFOR);
    render(<UnsortedQueue />);
    await waitFor(() => expect(shownTitles()).toEqual(['Okafor on echoes']));
    fireEvent.click(screen.getByRole('button', { name: /^Filters/ }));
    const show = screen.getByLabelText('Show') as HTMLSelectElement;

    fireEvent.change(show, { target: { value: 'sources' } });
    await waitFor(() => expect(shownTitles()).toEqual(['Okafor on echoes']));
    fireEvent.change(show, { target: { value: 'own_notes' } });
    await waitFor(() => expect(shownTitles()).toEqual(['My idea']));
    expect(screen.queryByRole('button', { name: /^Remove filter: notes from/ })).toBeNull();
    // The archived notes the listing turned on go with it.
    expect((screen.getByLabelText('Include archived') as HTMLInputElement).checked).toBe(false);
  });

  it('separates sources from my notes in the Filters sheet', async () => {
    render(<UnsortedQueue />);
    await screen.findByText('My idea');
    fireEvent.click(screen.getByRole('button', { name: 'Filters' }));
    const show = screen.getByLabelText('Show') as HTMLSelectElement;

    fireEvent.change(show, { target: { value: 'own_notes' } });
    await waitFor(() => expect(shownTitles()).toEqual(['My idea']));
    fireEvent.change(show, { target: { value: 'sources' } });
    await waitFor(() => expect(shownTitles().sort()).toEqual(['Chen on angles', 'Okafor on echoes']));
  });
});

describe('noteMatchesNoteboxProvenance', () => {
  it('matches core\'s provenance rule and counts as an active filter', () => {
    const [mine, chen] = activeNotes;
    const sourcesOnly = { ...DEFAULT_NOTEBOX_FILTERS, provenance: 'sources' as const };
    expect(noteMatchesNoteboxProvenance(mine, sourcesOnly)).toBe(false);
    expect(noteMatchesNoteboxProvenance(chen, sourcesOnly)).toBe(true);
    const fromOkafor = { ...DEFAULT_NOTEBOX_FILTERS, fromSource: { sourceId: OKAFOR.source_id, title: 'Okafor', includeArchivedBeforeListing: false } };
    expect(noteMatchesNoteboxProvenance(chen, fromOkafor)).toBe(false);
    expect(activeNoteboxFilterCount(sourcesOnly)).toBe(1);
    expect(activeNoteboxFilterCount({ ...fromOkafor, provenance: 'own_notes' })).toBe(2);
  });

  it('keeps a locked note\'s source hidden: no badge, and in neither provenance list', () => {
    const lockedChen = { ...activeNotes[1], pin_locked: true };
    expect(noteMatchesNoteboxProvenance(lockedChen, { ...DEFAULT_NOTEBOX_FILTERS, provenance: 'sources' })).toBe(false);
    expect(noteMatchesNoteboxProvenance(lockedChen, { ...DEFAULT_NOTEBOX_FILTERS, provenance: 'own_notes' })).toBe(false);
    expect(noteMatchesNoteboxProvenance(lockedChen, DEFAULT_NOTEBOX_FILTERS)).toBe(true);
    expect(shownNoteSourceOf(lockedChen)).toBeNull();
    expect(shownNoteSourceOf({ ...lockedChen, unlocked: true })).toEqual(CHEN);
  });
});
