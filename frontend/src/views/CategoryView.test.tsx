import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CategoryView } from './CategoryView';
import { useStore } from '../lib/store';
import type { Category } from '../types';

const apiMocks = vi.hoisted(() => ({
  listNotes: vi.fn(),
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

const workCategory: Category = { name: 'work', long_name: 'Work', heading_level: 2 };

beforeEach(() => {
  useStore.setState({
    activeCategory: 'work',
    categories: [workCategory],
    setCategories: vi.fn(),
    setActiveCategory: vi.fn(),
    setView: vi.fn(),
    openEditor: vi.fn(),
  });
  apiMocks.listNotes.mockResolvedValue([]);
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
  fireEvent.click(await screen.findByTitle('Edit category'));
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
  it('lists notes the category hides with a badge, but not note-level hidden ones', async () => {
    const note = (id: string, title: string, hiddenBy: string[]) => ({
      id, title, type: 'note', summary: '', body: '', categories: ['work'], sorted: false,
      metadata: { dates: { updated: '2026-12-01T00:00:00Z' } }, hidden_by_categories: hiddenBy,
    });
    apiMocks.listNotes.mockImplementation((visibility?: string) => Promise.resolve(
      visibility === 'hidden'
        ? [note('n2', 'Tucked away', ['work']), note('n3', 'Privately hidden', [])]
        : [note('n1', 'Visible', [])],
    ));

    render(<CategoryView />);

    expect(await screen.findByText('Tucked away')).toBeTruthy();
    expect(screen.getByText('Hidden by category #work')).toBeTruthy();
    expect(screen.getByText('Visible')).toBeTruthy();
    expect(screen.queryByText('Privately hidden')).toBeNull();
  });
});
