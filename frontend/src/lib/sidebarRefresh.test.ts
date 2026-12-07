import { describe, expect, it } from 'vitest';
import { shouldRefreshSidebarOnViewChange } from './sidebarRefresh';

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
