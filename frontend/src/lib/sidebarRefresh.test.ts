import { describe, expect, it, vi } from 'vitest';
import { refreshSidebarSummary, shouldRefreshSidebarOnViewChange } from './sidebarRefresh';
import { api } from './api';
import { useStore } from './store';

vi.mock('./api', () => ({ api: { sidebarSummary: vi.fn() } }));

describe('refreshSidebarSummary', () => {
  it('stores categories, category note counts and the Notebox count from one summary call', async () => {
    const garden = { name: 'garden', long_name: 'Garden', heading_level: 1, hidden_in_lists: false };
    vi.mocked(api.sidebarSummary).mockResolvedValue({
      categories: [garden], unsorted_note_count: 4, category_note_counts: { garden: 9 },
    });
    refreshSidebarSummary();
    await vi.waitFor(() => expect(useStore.getState().categoryNoteCounts).toEqual({ garden: 9 }));
    expect(useStore.getState().categories).toEqual([garden]);
    expect(useStore.getState().unsortedCount).toBe(4);
    expect(api.sidebarSummary).toHaveBeenCalledTimes(1);
  });

  it('drops a summary that arrives after the book was switched', async () => {
    const bookA = { name: 'A', path: '/books/a' } as NonNullable<ReturnType<typeof useStore.getState>['book']>;
    const bookB = { ...bookA, name: 'B', path: '/books/b' };
    useStore.setState({ book: bookA, categories: [], categoryNoteCounts: {}, unsortedCount: 0 });
    let resolveSummary!: (summary: Awaited<ReturnType<typeof api.sidebarSummary>>) => void;
    vi.mocked(api.sidebarSummary).mockReturnValue(new Promise((resolve) => { resolveSummary = resolve; }));
    refreshSidebarSummary();
    useStore.setState({ book: bookB });
    resolveSummary({
      categories: [{ name: 'old', long_name: 'Old', heading_level: 1, hidden_in_lists: false }],
      unsorted_note_count: 7,
      category_note_counts: { old: 3 },
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(useStore.getState().categories).toEqual([]);
    expect(useStore.getState().categoryNoteCounts).toEqual({});
    expect(useStore.getState().unsortedCount).toBe(0);
  });
});

describe('shouldRefreshSidebarOnViewChange', () => {
  it('fetches on the first render and when leaving the editor', () => {
    expect(shouldRefreshSidebarOnViewChange(null, 'unsorted')).toBe(true);
    expect(shouldRefreshSidebarOnViewChange('editor', 'book')).toBe(true);
  });

  it('never fetches on the way into the editor', () => {
    expect(shouldRefreshSidebarOnViewChange('unsorted', 'editor')).toBe(false);
  });

  it('skips leaving a view that keeps the sidebar current, but not one that can change it', () => {
    expect(shouldRefreshSidebarOnViewChange('book', 'search')).toBe(false);
    expect(shouldRefreshSidebarOnViewChange('stats', 'unsorted')).toBe(false);
    // The Notebox refreshes the sidebar itself after accepting a placement.
    expect(shouldRefreshSidebarOnViewChange('unsorted', 'book')).toBe(false);
    expect(shouldRefreshSidebarOnViewChange('category', 'book')).toBe(true);
    expect(shouldRefreshSidebarOnViewChange('worlds', 'book')).toBe(true);
    expect(shouldRefreshSidebarOnViewChange('trash', 'book')).toBe(true);
  });
});
