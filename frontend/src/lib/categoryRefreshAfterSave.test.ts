import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { CategoryListing, NoteDto } from '../types';

const apiMocks = vi.hoisted(() => ({ allCategories: vi.fn() }));
vi.mock('./api', () => ({ api: apiMocks }));

import { useStore } from './store';
import { refreshCategoriesIfNoteNamesNewOne } from './categoryRefreshAfterSave';

const journal: CategoryListing = { name: 'journal', long_name: 'Journal', heading_level: 2, hidden_in_lists: false };

function savedNote(fields: Partial<NoteDto>): NoteDto {
  return { id: 'n1', title: 't', summary: '', body: '', categories: [], ...fields } as NoteDto;
}

beforeEach(() => {
  vi.clearAllMocks();
  apiMocks.allCategories.mockResolvedValue([journal, { ...journal, name: 'garden' }]);
  useStore.setState({ categories: [journal] });
});

describe('refreshCategoriesIfNoteNamesNewOne', () => {
  it('does not rescan when every category the note names is already listed', () => {
    refreshCategoriesIfNoteNamesNewOne(savedNote({ categories: ['journal'], prior: { target: { category: 'journal' }, kind: 'new_paragraph' } }));
    expect(apiMocks.allCategories).not.toHaveBeenCalled();
  });

  it('refetches the list when a tag names a new category', async () => {
    refreshCategoriesIfNoteNamesNewOne(savedNote({ categories: ['journal', 'garden'] }));
    expect(apiMocks.allCategories).toHaveBeenCalledTimes(1);
    await vi.waitFor(() => expect(useStore.getState().categories.map((c) => c.name)).toEqual(['journal', 'garden']));
  });

  it('refetches when the note opens a category the list lacks', () => {
    refreshCategoriesIfNoteNamesNewOne(savedNote({ prior: { target: { category: 'garden' }, kind: 'new_paragraph' } }));
    expect(apiMocks.allCategories).toHaveBeenCalledTimes(1);
  });
});
