import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CategoryView } from './CategoryView';
import { useStore } from '../lib/store';
import type { CategoryListing } from '../types';

const apiMocks = vi.hoisted(() => ({
  listNotePreviews: vi.fn(),
  categoryHiddenNoteCount: vi.fn(),
  categoryEmbeddingStats: vi.fn(),
  createCategory: vi.fn(),
  allCategories: vi.fn(),
  listWorlds: vi.fn(),
}));

vi.mock('../lib/api', () => ({
  api: apiMocks,
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

const workCategory: CategoryListing = { name: 'work', long_name: 'Work', heading_level: 2, hidden_in_lists: false };

beforeEach(() => {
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
});

async function openEditorAndSave() {
  render(<CategoryView />);
  fireEvent.click(await screen.findByRole('button', { name: 'Edit category' }));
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
    expect(screen.queryByText('No notes in this category yet.')).toBeNull();
    expect(apiMocks.listNotePreviews).toHaveBeenCalledWith();
    expect(apiMocks.listNotePreviews).not.toHaveBeenCalledWith('hidden');
    expect((screen.getByTitle('Only empty categories can be deleted') as HTMLButtonElement).disabled).toBe(true);
  });
});
