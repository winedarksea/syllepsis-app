// Book View contents indent and its two empty states (nothing written yet / notes waiting in the
// Notebox, none placed).
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { BookView } from '../BookView';
import { useStore } from '../../lib/store';
import type { RenderItem } from '../../types';

const apiMocks = vi.hoisted(() => ({
  bookView: vi.fn(),
  renderNoteMarkdown: vi.fn(),
  platformBooksFolder: vi.fn(),
}));
vi.mock('../../lib/api', () => ({ api: apiMocks }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('../../components/Icon', () => ({ Icon: () => null }));
const createNoteMock = vi.hoisted(() => vi.fn());
vi.mock('../../lib/createNoteAndOpenEditor', () => ({ createNoteAndOpenEditor: createNoteMock }));

const originalResizeObserver = globalThis.ResizeObserver;
beforeAll(() => {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
afterAll(() => { globalThis.ResizeObserver = originalResizeObserver; });

beforeEach(() => {
  cleanup();
  vi.clearAllMocks();
  createNoteMock.mockResolvedValue({ id: 'new' });
  apiMocks.renderNoteMarkdown.mockImplementation(({ markdown }: { markdown: string }) => Promise.resolve(`<p>${markdown}</p>`));
  apiMocks.platformBooksFolder.mockResolvedValue(null);
  useStore.setState({ book: null, unsortedCount: 0, sidebarSummaryLoaded: true, openEditor: vi.fn(), setActiveCategory: vi.fn(), setView: vi.fn() });
});

describe('Book View contents', () => {
  it('indents each contents entry by its heading depth', async () => {
    const items: RenderItem[] = [
      { kind: 'heading', level: 2, depth: 0, text: 'House', category: 'house' },
      { kind: 'heading', level: 3, depth: 1, text: 'Kitchen', category: 'house/kitchen' },
      { kind: 'heading', level: 3, depth: 2, text: 'Sink', category: 'house/kitchen/sink' },
    ];
    apiMocks.bookView.mockResolvedValue(items);
    render(<BookView />);
    const contents = await screen.findByRole('navigation', { name: 'Table of contents' });
    const depthByEntry = Array.from(contents.querySelectorAll<HTMLElement>('.bv-toc-item'))
      .map((item) => [item.textContent, item.style.getPropertyValue('--toc-depth')]);
    expect(depthByEntry).toEqual([['House', '0'], ['Kitchen', '1'], ['Sink', '2']]);
  });
});

describe('Book View empty states', () => {
  it('offers a first note when there are no notes at all', async () => {
    apiMocks.bookView.mockResolvedValue([]);
    render(<BookView />);
    await screen.findByText('Write your first note');
    expect(screen.queryByText(/No sorted notes/)).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'New note' }));
    expect(createNoteMock).toHaveBeenCalledTimes(1);
  });

  it('shows neither empty state until the Notebox count is known', async () => {
    apiMocks.bookView.mockResolvedValue([]);
    useStore.setState({ sidebarSummaryLoaded: false });
    render(<BookView />);
    await waitFor(() => expect(screen.queryByText('Loading book…')).toBeNull());
    expect(screen.queryByText('Write your first note')).toBeNull();
    expect(screen.queryByText('Your book starts here')).toBeNull();

    act(() => useStore.setState({ sidebarSummaryLoaded: true, unsortedCount: 2 }));
    expect(screen.getByText('Your book starts here')).toBeTruthy();
  });

  it('points to the Notebox when notes exist but none are in the book', async () => {
    apiMocks.bookView.mockResolvedValue([]);
    useStore.setState({ unsortedCount: 3 });
    render(<BookView />);
    await screen.findByText('Your book starts here');
    expect(screen.getByText(/Notes enter the book once you place them/)).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Open Notebox →' }));
    expect(useStore.getState().setView).toHaveBeenCalledWith('unsorted');
  });
});
