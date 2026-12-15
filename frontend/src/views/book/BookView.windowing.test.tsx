// Book View mounts only the blocks near the viewport. jsdom has no layout, so the scroller and
// blocks get fixed sizes and scrollTo moves scrollTop, which is all the virtualizer reads.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { BookView } from '../BookView';
import { dropHeldListView } from '../../lib/heldListViewStore';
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

const SCROLLER_HEIGHT_PX = 800;
const BLOCK_HEIGHT_PX = 100;
const CHAPTER_COUNT = 20;
const NOTES_PER_CHAPTER = 50;

function stressBook(): RenderItem[] {
  const items: RenderItem[] = [];
  for (let chapter = 0; chapter < CHAPTER_COUNT; chapter++) {
    items.push({ kind: 'heading', level: 2, depth: 0, text: `Chapter ${chapter}`, category: `chapter-${chapter}` });
    for (let n = 0; n < NOTES_PER_CHAPTER; n++) {
      items.push({
        kind: 'note', id: `c${chapter}n${n}`, title: '', summary: '', body: `Note ${chapter}.${n}`,
        join: 'new_paragraph', list_depth: 0, indented: false, numbered: false, pin_locked: false,
      });
    }
  }
  return items;
}

const patchedProperties = ['clientHeight', 'clientWidth', 'offsetHeight', 'scrollHeight'] as const;
const originalDescriptors = new Map<string, PropertyDescriptor | undefined>();
const originalScrollTo = HTMLElement.prototype.scrollTo;
const originalGetBoundingClientRect = HTMLElement.prototype.getBoundingClientRect;
const originalResizeObserver = globalThis.ResizeObserver;

function isScroller(element: HTMLElement) { return element.classList.contains('bv-root'); }

beforeAll(() => {
  for (const property of patchedProperties) {
    originalDescriptors.set(property, Object.getOwnPropertyDescriptor(HTMLElement.prototype, property));
  }
  Object.defineProperty(HTMLElement.prototype, 'clientHeight', {
    configurable: true, get(this: HTMLElement) { return isScroller(this) ? SCROLLER_HEIGHT_PX : 0; },
  });
  Object.defineProperty(HTMLElement.prototype, 'clientWidth', {
    configurable: true, get(this: HTMLElement) { return isScroller(this) ? 400 : 0; },
  });
  Object.defineProperty(HTMLElement.prototype, 'offsetHeight', {
    configurable: true, get(this: HTMLElement) { return this.classList.contains('bv-block') ? BLOCK_HEIGHT_PX : 0; },
  });
  Object.defineProperty(HTMLElement.prototype, 'scrollHeight', {
    configurable: true,
    // Like a real scroller, follows the spacer's current (estimated, then measured) height.
    get(this: HTMLElement) {
      if (!isScroller(this)) return 0;
      return parseFloat(this.querySelector<HTMLElement>('.bv-document')?.style.height ?? '0');
    },
  });
  // The document moves up as the scroller scrolls; a held scroll position would otherwise be
  // measured as space above the document.
  HTMLElement.prototype.getBoundingClientRect = function getBoundingClientRect(this: HTMLElement) {
    const scrolledBy = this.classList.contains('bv-document') ? this.closest('.bv-root')?.scrollTop ?? 0 : 0;
    return new DOMRect(0, -scrolledBy, 0, 0);
  };
  HTMLElement.prototype.scrollTo = function scrollTo(this: HTMLElement, options?: ScrollToOptions | number) {
    if (typeof options === 'object' && options.top !== undefined) this.scrollTop = options.top;
    this.dispatchEvent(new Event('scroll'));
  } as typeof HTMLElement.prototype.scrollTo;
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

afterAll(() => {
  for (const [property, descriptor] of originalDescriptors) {
    if (descriptor) Object.defineProperty(HTMLElement.prototype, property, descriptor);
    else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[property];
  }
  HTMLElement.prototype.getBoundingClientRect = originalGetBoundingClientRect;
  HTMLElement.prototype.scrollTo = originalScrollTo;
  globalThis.ResizeObserver = originalResizeObserver;
});

beforeEach(() => {
  cleanup();
  vi.clearAllMocks();
  dropHeldListView();
  apiMocks.bookView.mockResolvedValue(stressBook());
  apiMocks.renderNoteMarkdown.mockImplementation(({ markdown }: { markdown: string }) => Promise.resolve(`<p>${markdown}</p>`));
  apiMocks.platformBooksFolder.mockResolvedValue(null);
  useStore.setState({ book: null, openEditor: vi.fn(), setActiveCategory: vi.fn(), setView: vi.fn() });
});

async function renderLoadedBook() {
  render(<BookView />);
  await screen.findByRole('heading', { name: 'Chapter 0' });
}

describe('Book View windowing', () => {
  it('mounts only the blocks near the viewport, not the whole book', async () => {
    await renderLoadedBook();
    const mountedBlocks = document.querySelectorAll('.bv-block').length;
    expect(mountedBlocks).toBeGreaterThan(0);
    expect(mountedBlocks).toBeLessThan(40);
    expect(screen.queryByRole('heading', { name: 'Chapter 19' })).toBeNull();
    // Markdown is only rendered for mounted notes, not the 1,000 in the book.
    expect(apiMocks.renderNoteMarkdown.mock.calls.length).toBeLessThan(40);
  });

  it('jumps to an off-screen chapter from the contents and mounts it', async () => {
    await renderLoadedBook();
    const contents = screen.getByRole('navigation', { name: 'Table of contents' });
    const lastChapterLink = Array.from(contents.querySelectorAll('a')).find((a) => a.textContent === 'Chapter 19');
    expect(lastChapterLink).toBeDefined();

    await act(async () => { fireEvent.click(lastChapterLink!); });

    await waitFor(() => expect(screen.getByRole('heading', { name: 'Chapter 19' })).toBeTruthy());
    expect(screen.queryByRole('heading', { name: 'Chapter 0' })).toBeNull();
  });

  it('opens a mounted note in Read mode when it is clicked', async () => {
    await renderLoadedBook();
    const firstNote = await screen.findByText('Note 0.0');
    fireEvent.click(firstNote);
    expect(useStore.getState().openEditor).toHaveBeenCalledWith('c0n0', 'read');
  });

  it('lists a chapter\'s notes on demand and jumps to one that is not mounted', async () => {
    await renderLoadedBook();
    expect(screen.queryByRole('link', { name: 'Note 15.30' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Notes in Chapter 15' }));
    expect(screen.queryByRole('article', { name: 'Note 15.30' })).toBeNull();

    await act(async () => { fireEvent.click(screen.getByRole('link', { name: 'Note 15.30' })); });

    const note = await screen.findByRole('article', { name: 'Note 15.30' });
    // Aligned with the top: the block's offset in the document is the scroll position.
    await waitFor(() => {
      const scroller = document.querySelector<HTMLElement>('.bv-root')!;
      expect(note.closest<HTMLElement>('.bv-block')!.style.transform).toBe(`translateY(${scroller.scrollTop}px)`);
    });
  });

  it('comes back to the same note after the reader opened one', async () => {
    useStore.setState({
      book: { name: 'Stress', path: '/books/stress', book_id: 'stress', open_warning: null, sync_notice: null },
    });
    const { unmount } = render(<BookView />);
    await screen.findByRole('heading', { name: 'Chapter 0' });
    fireEvent.click(screen.getByRole('button', { name: 'Notes in Chapter 15' }));
    await act(async () => { fireEvent.click(screen.getByRole('link', { name: 'Note 15.30' })); });
    await screen.findByRole('article', { name: 'Note 15.30' });
    unmount();

    render(<BookView />);
    await screen.findByRole('article', { name: 'Note 15.30' });
    expect(screen.getByRole('button', { name: 'Notes in Chapter 15' }).getAttribute('aria-expanded')).toBe('true');
  });

  it('marks the chapter scrolled to from the contents as the current one', async () => {
    await renderLoadedBook();
    const contents = screen.getByRole('navigation', { name: 'Table of contents' });
    const chapterLink = (name: string) => Array.from(contents.querySelectorAll('a')).find((a) => a.textContent === name)!;
    expect(chapterLink('Chapter 0').getAttribute('aria-current')).toBe('location');

    await act(async () => { fireEvent.click(chapterLink('Chapter 12')); });

    await waitFor(() => expect(chapterLink('Chapter 12').getAttribute('aria-current')).toBe('location'));
    expect(contents.querySelectorAll('[aria-current]').length).toBe(1);
  });
});
