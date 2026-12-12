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
