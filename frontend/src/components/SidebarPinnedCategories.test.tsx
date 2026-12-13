import { cleanup, fireEvent, render, renderHook, screen } from '@testing-library/react';
import { act } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installLocalStorageStub } from '../editor/editorTestFixtures';
import {
  pinnedCategoryListings, readPinnedCategoryNames, usePinnedCategoriesStore,
} from '../lib/pinnedCategories';
import { useStore } from '../lib/store';
import type { CategoryListing } from '../types';
import { useCategoryPinAction } from '../views/useCategoryPinAction';
import { Sidebar } from './Sidebar';

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => vi.fn()),
}));

vi.mock('../lib/api', () => ({
  api: {
    cloudSyncProviderStatuses: vi.fn(async () => []),
    gitStatus: vi.fn(async () => ({ is_repository: false })),
    operationalActivitySummary: vi.fn(async () => ({})),
  },
}));

vi.mock('./Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const FIELD_NOTES_PATH = '/books/field-notes';
const GARDEN_PATH = '/books/garden';

function listing(name: string, longName: string, hiddenInLists = false): CategoryListing {
  return { name, long_name: longName, heading_level: 1, hidden_in_lists: hiddenInLists } as CategoryListing;
}

function renderSidebar() {
  return render(
    <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={vi.fn()} />,
  );
}

beforeEach(() => {
  // vitest's jsdom localStorage is unusable; pins are stored there.
  installLocalStorageStub();
  usePinnedCategoriesStore.setState({ pinnedNamesByBookPath: {} });
  useStore.setState({
    book: { name: 'Field Notes', path: FIELD_NOTES_PATH, book_id: 'field', open_warning: null },
    view: 'unsorted',
    activeCategory: null,
    categories: [listing('roses', 'Roses'), listing('tulips', 'Tulips'), listing('diary', 'Diary', true)],
    categoryNoteCounts: { roses: 4, tulips: 1 },
    hideSidebarBadges: false,
    diagnosticsIssueCount: 0,
    desktopSidebarCollapsed: false,
  });
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

describe('pinned categories', () => {
  it('stores pins per book, in pin order, without duplicates', () => {
    const { setCategoryPinned } = usePinnedCategoriesStore.getState();
    setCategoryPinned(FIELD_NOTES_PATH, 'tulips', true);
    setCategoryPinned(FIELD_NOTES_PATH, 'roses', true);
    setCategoryPinned(FIELD_NOTES_PATH, 'tulips', true);
    setCategoryPinned(GARDEN_PATH, 'roses', true);
    expect(readPinnedCategoryNames(FIELD_NOTES_PATH)).toEqual(['tulips', 'roses']);
    expect(readPinnedCategoryNames(GARDEN_PATH)).toEqual(['roses']);

    setCategoryPinned(FIELD_NOTES_PATH, 'tulips', false);
    expect(readPinnedCategoryNames(FIELD_NOTES_PATH)).toEqual(['roses']);
  });

  it('skips pins whose category is gone or now hidden in lists', () => {
    const categories = [listing('roses', 'Roses'), listing('diary', 'Diary', true)];
    expect(pinnedCategoryListings(['gone', 'diary', 'roses'], categories).map((category) => category.name))
      .toEqual(['roses']);
  });

  it('shows no Pinned section until a category is pinned', () => {
    renderSidebar();
    expect(screen.queryByRole('navigation', { name: 'Pinned categories' })).toBeNull();
  });

  it('lists pins above Tools and opens the category from there', () => {
    localStorage.setItem(`syllepsis.pinnedCategories.${FIELD_NOTES_PATH}`, JSON.stringify(['tulips', 'diary']));
    renderSidebar();

    const pinnedNav = screen.getByRole('navigation', { name: 'Pinned categories' });
    const pinnedButtons = Array.from(pinnedNav.querySelectorAll('button'));
    expect(pinnedButtons.map((button) => button.getAttribute('aria-label'))).toEqual(['Tulips, 1 note']);
    const toolsToggle = screen.getByRole('button', { name: /Tools/ });
    expect(pinnedNav.compareDocumentPosition(toolsToggle) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    fireEvent.click(pinnedButtons[0]);
    expect(useStore.getState()).toMatchObject({ view: 'category', activeCategory: 'tulips' });
  });

  it('pins and unpins the open category from its header action, and the sidebar follows', () => {
    renderSidebar();
    const { result } = renderHook(() => useCategoryPinAction('roses'));
    expect(result.current?.label).toBe('Pin to sidebar');

    act(() => result.current?.onSelect());
    expect(result.current?.label).toBe('Unpin from sidebar');
    expect(screen.getByRole('navigation', { name: 'Pinned categories' }).textContent).toContain('Roses');

    act(() => result.current?.onSelect());
    expect(screen.queryByRole('navigation', { name: 'Pinned categories' })).toBeNull();
    expect(readPinnedCategoryNames(FIELD_NOTES_PATH)).toEqual([]);
  });

  it('offers no pin action without an open book', () => {
    useStore.setState({ book: null });
    const { result } = renderHook(() => useCategoryPinAction('roses'));
    expect(result.current).toBeNull();
  });
});
