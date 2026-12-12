// The narrow Contents drawer is fixed below the header and banners; its offset must follow their
// measured height, which grows when the header tools wrap onto more rows.
import { act, cleanup, render, screen } from '@testing-library/react';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { BookView } from '../BookView';
import { useStore } from '../../lib/store';
import { useBookCoverStore } from '../../lib/bookCoverStore';
import type { RenderItem } from '../../types';

const apiMocks = vi.hoisted(() => ({
  bookView: vi.fn(),
  renderNoteMarkdown: vi.fn(),
  platformBooksFolder: vi.fn(),
  getBookCover: vi.fn(),
}));
vi.mock('../../lib/api', () => ({ api: apiMocks }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('../../components/Icon', () => ({ Icon: () => null }));

const SINGLE_ROW_HEADER_HEIGHT_PX = 73;
const WRAPPED_HEADER_HEIGHT_PX = 129;

const originalResizeObserver = globalThis.ResizeObserver;
const originalGetBoundingClientRect = HTMLElement.prototype.getBoundingClientRect;
let topChromeHeightPx = SINGLE_ROW_HEADER_HEIGHT_PX;
const topChromeObserverCallbacks: Array<() => void> = [];

beforeAll(() => {
  HTMLElement.prototype.getBoundingClientRect = function getBoundingClientRect(this: HTMLElement) {
    const height = this.classList.contains('bv-top-chrome') ? topChromeHeightPx : 0;
    return { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: height, width: 0, height, toJSON: () => ({}) } as DOMRect;
  };
  globalThis.ResizeObserver = class {
    private readonly callback: () => void;
    constructor(callback: () => void) { this.callback = callback; }
    observe(element: Element) {
      if (element.classList.contains('bv-top-chrome')) topChromeObserverCallbacks.push(this.callback);
    }
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

afterAll(() => {
  HTMLElement.prototype.getBoundingClientRect = originalGetBoundingClientRect;
  globalThis.ResizeObserver = originalResizeObserver;
});

beforeEach(() => {
  cleanup();
  vi.clearAllMocks();
  topChromeHeightPx = SINGLE_ROW_HEADER_HEIGHT_PX;
  topChromeObserverCallbacks.length = 0;
  const items: RenderItem[] = [
    { kind: 'heading', level: 2, depth: 0, text: 'Chapter 0', category: 'chapter-0' },
    {
      kind: 'note', id: 'n0', title: '', summary: '', body: 'Note 0',
      join: 'new_paragraph', list_depth: 0, indented: false, numbered: false, pin_locked: false,
    },
  ];
  apiMocks.bookView.mockResolvedValue(items);
  apiMocks.renderNoteMarkdown.mockImplementation(({ markdown }: { markdown: string }) => Promise.resolve(`<p>${markdown}</p>`));
  apiMocks.platformBooksFolder.mockResolvedValue(null);
  apiMocks.getBookCover.mockResolvedValue(null);
  useBookCoverStore.setState({ bookId: null, cover: null });
  useStore.setState({ book: null, openEditor: vi.fn(), setActiveCategory: vi.fn(), setView: vi.fn() });
});

function narrowTocOffset(): string {
  const root = document.querySelector<HTMLElement>('.bv-root');
  return root?.style.getPropertyValue('--bv-narrow-toc-offset') ?? '';
}

describe('Book View narrow contents offset', () => {
  it('sets the offset from the measured header height and follows it when the header wraps', async () => {
    render(<BookView />);
    await screen.findByRole('button', { name: 'Contents' });
    expect(narrowTocOffset()).toBe(`${SINGLE_ROW_HEADER_HEIGHT_PX}px`);
    expect(topChromeObserverCallbacks.length).toBeGreaterThan(0);

    topChromeHeightPx = WRAPPED_HEADER_HEIGHT_PX;
    act(() => { for (const callback of topChromeObserverCallbacks) callback(); });

    expect(narrowTocOffset()).toBe(`${WRAPPED_HEADER_HEIGHT_PX}px`);
  });
});

describe('Book View cover', () => {
  it('shows the book cover emoji beside the title', async () => {
    apiMocks.getBookCover.mockResolvedValue('🌲');
    useStore.setState({ book: { name: 'Field Book', path: '/b', book_id: 'book-1', open_warning: null } });
    render(<BookView />);
    const title = await screen.findByRole('heading', { name: /Field Book/ });
    await vi.waitFor(() => expect(title.querySelector('.bv-cover-icon')?.textContent).toBe('🌲'));
    expect(apiMocks.getBookCover).toHaveBeenCalledWith('book-1');
  });
});
