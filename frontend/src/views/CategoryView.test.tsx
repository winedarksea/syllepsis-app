import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CategoryView } from './CategoryView';
import { useStore } from '../lib/store';
import { installLocalStorageStub, unlockedNote } from '../editor/editorTestFixtures';
import { LIST_SORT_STORAGE_KEYS } from '../lib/listSortPreferenceStore';
import { formatListDate } from '../lib/formatDate';
import type { CategoryListing, NoteDto } from '../types';

const apiMocks = vi.hoisted(() => ({
  listNotePreviews: vi.fn(),
  categoryHiddenNoteCount: vi.fn(),
  categoryEmbeddingStats: vi.fn(),
  createCategory: vi.fn(),
  allCategories: vi.fn(),
  listWorlds: vi.fn(),
  createNote: vi.fn(),
  getNote: vi.fn(),
}));

vi.mock('../lib/api', () => ({
  api: apiMocks,
  LIST_BODY_PREVIEW_MAX_CHARS: 280,
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const workCategory: CategoryListing = { name: 'work', long_name: 'Work', heading_level: 2, hidden_in_lists: false };

beforeEach(() => {
  // vitest's jsdom localStorage is unusable; the sort preference reads and writes it.
  installLocalStorageStub();
  useStore.setState({
    activeCategory: 'work',
    categories: [workCategory],
    setCategories: vi.fn(),
    setActiveCategory: vi.fn(),
    setView: vi.fn(),
    openEditor: vi.fn(),
  });
  apiMocks.listNotePreviews.mockResolvedValue([]);
  apiMocks.categoryHiddenNoteCount.mockResolvedValue(0);
  apiMocks.categoryEmbeddingStats.mockResolvedValue({ total_notes: 0, embedded_notes: 0, has_vector: false });
  apiMocks.createCategory.mockResolvedValue(undefined);
  apiMocks.allCategories.mockResolvedValue([workCategory]);
  apiMocks.listWorlds.mockResolvedValue([]);
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

async function openCategoryMenu() {
  fireEvent.click(await screen.findByRole('button', { name: 'More actions' }));
}

async function openCategoryEditor() {
  await openCategoryMenu();
  fireEvent.click(screen.getByRole('menuitem', { name: 'Edit category' }));
}

async function openEditorAndSave() {
  render(<CategoryView />);
  await openCategoryEditor();
  fireEvent.click(screen.getByRole('button', { name: 'Save' }));
}

describe('CategoryView editor save', () => {
  it('shows the error and keeps the editor open when saving the category fails', async () => {
    apiMocks.createCategory.mockRejectedValue(new Error('disk full'));

    await openEditorAndSave();

    expect((await screen.findByRole('alert')).textContent).toContain('disk full');
    expect(screen.getByRole('button', { name: 'Save' })).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled).toBe(false);
    expect(apiMocks.allCategories).not.toHaveBeenCalled();
  });

  it('shows the error when the saved category list cannot be reloaded', async () => {
    apiMocks.allCategories.mockRejectedValue(new Error('reload failed'));

    await openEditorAndSave();

    await waitFor(() => expect(apiMocks.createCategory).toHaveBeenCalledTimes(1));
    expect((await screen.findByRole('alert')).textContent).toContain('reload failed');
  });
});

describe('CategoryView notes hidden by the category', () => {
  it('shows only a count of the notes the category hides, never the notes', async () => {
    apiMocks.listNotePreviews.mockResolvedValue([]);
    apiMocks.categoryHiddenNoteCount.mockResolvedValue(3);

    render(<CategoryView />);

    expect(await screen.findByText(/3 notes hidden by this category/)).toBeTruthy();
    expect(screen.queryByText('No notes in this category yet')).toBeNull();
    expect(apiMocks.listNotePreviews).toHaveBeenCalledWith();
    expect(apiMocks.listNotePreviews).not.toHaveBeenCalledWith('hidden');
    await openCategoryMenu();
    expect((screen.getByTitle('Only empty categories can be deleted') as HTMLButtonElement).disabled).toBe(true);
  });
});

function workNote(id: string, title: string, updated: string, overrides: Partial<NoteDto> = {}): NoteDto {
  const base = unlockedNote();
  return {
    ...base,
    id,
    title,
    categories: ['work'],
    metadata: { ...base.metadata, dates: { created: updated, updated } },
    ...overrides,
  };
}

function shownTitles(): string[] {
  return Array.from(document.querySelectorAll('.list-row__title')).map((title) => title.textContent ?? '');
}

describe('CategoryView note list', () => {
  const notes = [
    workNote('n-banana', 'Banana', '2026-07-02T00:00:00Z', { sorted: true }),
    workNote('n-cherry', 'Cherry', '2026-07-03T00:00:00Z'),
    workNote('n-apple', 'Apple', '2026-07-01T00:00:00Z'),
  ];

  it('sorts by the chosen order and remembers it for the next visit', async () => {
    apiMocks.listNotePreviews.mockResolvedValue(notes);

    render(<CategoryView />);
    await screen.findByText('Cherry');
    expect(shownTitles()).toEqual(['Cherry', 'Banana', 'Apple']);

    fireEvent.click(screen.getByRole('button', { name: 'Sorted by updated, latest first' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Title' }));

    expect(shownTitles()).toEqual(['Apple', 'Banana', 'Cherry']);
    expect(JSON.parse(localStorage.getItem(LIST_SORT_STORAGE_KEYS.category) ?? 'null'))
      .toEqual({ field: 'title', direction: 'asc' });

    cleanup();
    render(<CategoryView />);
    await screen.findByText('Cherry');
    expect(shownTitles()).toEqual(['Apple', 'Banana', 'Cherry']);
    expect(screen.getByRole('button', { name: 'Sorted by title, A to Z' })).toBeTruthy();
  });

  it('says whether each note is in the book, with the date last on the meta line', async () => {
    apiMocks.listNotePreviews.mockResolvedValue(notes);

    render(<CategoryView />);
    await screen.findByText('Cherry');

    const metaLines = Array.from(document.querySelectorAll('.list-row__meta-line'));
    expect(metaLines.map((line) => line.firstElementChild?.firstElementChild?.textContent)).toEqual(['Not in book', 'In book', 'Not in book']);
    for (const line of metaLines) {
      expect(line.firstElementChild?.lastElementChild?.classList.contains('list-row__date')).toBe(true);
      for (const child of Array.from(line.children)) expect(child.textContent?.trim()).not.toBe('');
    }
    expect(metaLines.map((line) => line.querySelector('.list-row__date-full')?.textContent)).toEqual(
      ['Cherry', 'Banana', 'Apple'].map((title) => {
        const note = notes.find((candidate) => candidate.title === title)!;
        return `Updated ${formatListDate(note.metadata.dates.updated)}`;
      }),
    );
    for (const oldWording of ['Sorted', 'Unsorted']) expect(screen.queryByText(oldWording)).toBeNull();
    expect(document.querySelector('.list-row-column ul')).toBeTruthy();
  });

  it('shows the empty state and no sort control when the category has no notes', async () => {
    render(<CategoryView />);

    expect(await screen.findByText('No notes in this category yet')).toBeTruthy();
    expect(document.querySelector('.empty-state')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Sorted by/ })).toBeNull();
  });

  it('keeps heading level and embedding coverage in the category editor, not the header', async () => {
    apiMocks.listNotePreviews.mockResolvedValue(notes);
    apiMocks.categoryEmbeddingStats.mockResolvedValue({ total_notes: 3, embedded_notes: 2, has_vector: true });
    render(<CategoryView />);
    await screen.findByText('Cherry');
    expect(document.querySelector('.page-header')?.textContent).not.toMatch(/H2|embedded/);
    expect(apiMocks.categoryEmbeddingStats).not.toHaveBeenCalled();

    await openCategoryEditor();
    expect(await screen.findByText('2 of 3 notes embedded · category vector ready')).toBeTruthy();
    expect((screen.getByRole('combobox', { name: 'Heading level in book view' }) as HTMLSelectElement).value).toBe('2');
  });

  it('hides the sort control when there is only one note', async () => {
    apiMocks.listNotePreviews.mockResolvedValue([notes[0]]);

    render(<CategoryView />);
    await screen.findByText('Banana');

    expect(screen.queryByRole('button', { name: /^Sorted by/ })).toBeNull();
  });

  it('re-sorts when a refresh brings changed dates', async () => {
    apiMocks.listNotePreviews.mockResolvedValue(notes);
    render(<CategoryView />);
    await screen.findByText('Cherry');
    expect(shownTitles()).toEqual(['Cherry', 'Banana', 'Apple']);

    // Apple was edited since: it now has the latest updated date.
    apiMocks.listNotePreviews.mockResolvedValue([
      ...notes.slice(0, 2),
      workNote('n-apple', 'Apple', '2026-07-09T00:00:00Z'),
    ]);
    // Changing the active category reloads the page; coming back to 'work' fetches again.
    act(() => useStore.setState({ activeCategory: 'other' }));
    await waitFor(() => expect(apiMocks.listNotePreviews).toHaveBeenCalledTimes(2));
    act(() => useStore.setState({ activeCategory: 'work' }));
    await waitFor(() => expect(shownTitles()).toEqual(['Apple', 'Cherry', 'Banana']));
  });
});

describe('CategoryView search in this category', () => {
  it('opens Search filtered to exactly this category', async () => {
    const openSearchFilteredToCategories = vi.fn();
    useStore.setState({ openSearchFilteredToCategories });
    apiMocks.listNotePreviews.mockResolvedValue([workNote('n-apple', 'Apple', '2026-07-01T00:00:00Z')]);

    render(<CategoryView />);
    fireEvent.click(await screen.findByRole('button', { name: 'Search in Work' }));

    expect(openSearchFilteredToCategories).toHaveBeenCalledWith(['work']);
  });

  it('offers no search when the category or one above it keeps its notes out of search', async () => {
    const researchCategory: CategoryListing = {
      name: 'research', long_name: 'Research', heading_level: 1, hidden_in_lists: false, exclude_from_search: true,
    };
    useStore.setState({ categories: [researchCategory, { ...workCategory, parent: 'research' }] });
    apiMocks.listNotePreviews.mockResolvedValue([workNote('n-apple', 'Apple', '2026-07-01T00:00:00Z')]);

    render(<CategoryView />);
    await screen.findByText('Apple');

    expect(screen.queryByRole('button', { name: 'Search in Work' })).toBeNull();
  });

  it('offers no search when the category lists no notes', async () => {
    render(<CategoryView />);

    await screen.findByText('No notes in this category yet');
    expect(screen.queryByRole('button', { name: 'Search in Work' })).toBeNull();
  });
});
