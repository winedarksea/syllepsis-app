// Book View ▸ Arrange and ▸ Completion log against the mock backend: a move shows its neighbour
// preview, writes on confirm, and its Undo toast restores the order; the per-chapter link opens the
// Notebox on To place for that category; the log groups finished tasks.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { BookView } from '../BookView';
import { useStore } from '../../lib/store';
import { dropHeldListView } from '../../lib/heldListViewStore';
import { useToastStore } from '../../lib/toastStore';
import { useNoteboxCategoryFocusStore } from '../notebox/noteboxCategoryFocus';
import { arrangeTestBackend, noteIdTitled, openArrangeTestBook } from './bookArrangeTestBackend';

const bookViewReads = vi.hoisted(() => ({ failNext: false }));

vi.mock('../../lib/api', () => ({
  api: {
    bookView: () => {
      if (!bookViewReads.failNext) return arrangeTestBackend.call('book_view');
      bookViewReads.failNext = false;
      return Promise.reject(new Error('book view read failed'));
    },
    listNotePreviews: (visibility?: string) => arrangeTestBackend.call('list_notes', { visibility, bodyPreview: true }),
    completionLog: () => arrangeTestBackend.call('completion_log', { todayDate: '2026-12-12' }),
    renderNoteMarkdown: ({ markdown }: { markdown: string }) => Promise.resolve(`<p>${markdown}</p>`),
    platformBooksFolder: () => Promise.resolve(null),
  },
}));
vi.mock('../../lib/placementApi', async () => ({
  placementApi: (await import('./bookArrangeTestBackend')).arrangeTestPlacementApi,
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('../../components/Icon', () => ({ Icon: () => null }));

const originalResizeObserver = globalThis.ResizeObserver;
beforeAll(() => {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});
afterAll(() => { globalThis.ResizeObserver = originalResizeObserver; });

const setViewMock = vi.fn();
beforeEach(async () => {
  cleanup();
  setViewMock.mockReset();
  bookViewReads.failNext = false;
  useToastStore.getState().dismissAllToasts();
  // Book View holds its document on unmount; each test starts from its own fresh book.
  dropHeldListView();
  await openArrangeTestBook();
  useStore.setState({
    book: { name: 'House Notes', path: '/Users/me/Books/house-notes', book_id: 'book-house-notes', open_warning: null, sync_notice: null },
    openEditor: vi.fn(), setActiveCategory: vi.fn(), setView: setViewMock,
  });
});

const principleTitles = () => {
  const chapter = screen.getByRole('region', { name: 'Design Principles' });
  return Array.from(chapter.querySelectorAll('.bv-arrange-row__title')).map((title) => title.textContent);
};

async function openArrange() {
  render(<BookView />);
  fireEvent.click(await screen.findByRole('button', { name: 'Arrange' }));
  await screen.findByRole('region', { name: 'Design Principles' });
}

describe('Book View ▸ Arrange', () => {
  it('previews a move, writes it on confirm, and undoes it from the toast', async () => {
    await openArrange();
    expect(principleTitles()).toEqual(['Function over form', 'Get it right the first time', 'Private spaces can be small']);
    expect(screen.getByRole('button', { name: 'Move up: Function over form' })).toHaveProperty('disabled', true);

    fireEvent.click(screen.getByRole('button', { name: 'Move up: Private spaces can be small' }));
    const confirm = await screen.findByRole('button', { name: 'Move here' });
    const preview = screen.getByRole('region', { name: 'Preview' });
    const textsOf = (selector: string) => Array.from(preview.querySelectorAll(selector)).map((element) => element.textContent);
    expect(textsOf('.placement-preview__neighbour-title, .placement-preview__note-title'))
      .toEqual(['Function over form', 'Private spaces can be small', 'Get it right the first time']);
    expect(textsOf('.placement-preview__prose')).toEqual([
      'We have a beautiful mosaic on the entryway floor; I do not think anyone has ever noticed it.',
      'Community spaces should be large and open.',
      'Remodelling is much more expensive than building well once.',
    ]);
    expect(principleTitles()).toEqual(['Function over form', 'Get it right the first time', 'Private spaces can be small']);

    fireEvent.click(confirm);
    await waitFor(() => expect(principleTitles())
      .toEqual(['Function over form', 'Private spaces can be small', 'Get it right the first time']));
    const [toast] = useToastStore.getState().queuedToasts;
    expect(toast.message).toBe('Moved “Private spaces can be small” up.');

    await act(async () => { toast.action!.onAction(); });
    await waitFor(() => expect(principleTitles())
      .toEqual(['Function over form', 'Get it right the first time', 'Private spaces can be small']));
    expect(useToastStore.getState().queuedToasts.some((queued) => queued.message === 'Move undone.')).toBe(true);
  });

  it('names the note that will newly follow the moved note in its preview', async () => {
    const [first, second] = await arrangeTestBackend.call('unsorted_notes') as { id: string; title: string }[];
    const placeAfter = (id: string, anchorId: string) => arrangeTestBackend.call('place_note', {
      id, target: { kind: 'after_note', after_id: anchorId, join: 'new_paragraph' }, addCategory: null,
    });
    await placeAfter(first.id, noteIdTitled('Function over form'));
    await placeAfter(second.id, first.id);
    await openArrange();
    fireEvent.click(screen.getByRole('button', { name: `Move up: ${second.title}` }));
    await screen.findByRole('button', { name: 'Move here' });
    expect(screen.getByRole('region', { name: 'Preview' }).textContent).toContain(`${first.title} will now follow this note.`);
  });

  it('Undo pressed after Done still refreshes Book View', async () => {
    await openArrange();
    fireEvent.click(screen.getByRole('button', { name: 'Move up: Private spaces can be small' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Move here' }));
    await waitFor(() => expect(useToastStore.getState().queuedToasts).toHaveLength(1));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    const [toast] = useToastStore.getState().queuedToasts;
    await act(async () => { toast.action!.onAction(); });
    await waitFor(() => expect(useToastStore.getState().queuedToasts.some((queued) => queued.message === 'Move undone.')).toBe(true));
    fireEvent.click(screen.getByRole('button', { name: 'Arrange' }));
    await waitFor(() => expect(principleTitles())
      .toEqual(['Function over form', 'Get it right the first time', 'Private spaces can be small']));
  });

  it('does not call a move exact when the book could not be read back', async () => {
    await openArrange();
    fireEvent.click(screen.getByRole('button', { name: 'Move up: Private spaces can be small' }));
    const confirm = await screen.findByRole('button', { name: 'Move here' });
    bookViewReads.failNext = true;
    fireEvent.click(confirm);
    await waitFor(() => expect(useToastStore.getState().queuedToasts).toHaveLength(1));
    const [toast] = useToastStore.getState().queuedToasts;
    expect(toast.kind).toBe('info');
    expect(toast.message).toMatch(/could not be read back/);
  });

  it('cancelling a previewed move writes nothing', async () => {
    await openArrange();
    fireEvent.click(screen.getByRole('button', { name: 'Move down: Function over form' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Move here' }));
    await waitFor(() => expect(principleTitles()[0]).toBe('Get it right the first time'));
    fireEvent.click(screen.getByRole('button', { name: 'Move down: Function over form' }));
    await screen.findByRole('button', { name: 'Move here' });
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('button', { name: 'Move here' })).toBeNull();
    expect(principleTitles()).toEqual(['Get it right the first time', 'Function over form', 'Private spaces can be small']);
  });

  it('says why a move it cannot make exactly is refused, and writes nothing', async () => {
    await arrangeTestBackend.call('place_note', {
      id: noteIdTitled('Get it right the first time'),
      target: { kind: 'after_note', after_id: noteIdTitled('Function over form'), join: 'new_paragraph' },
      addCategory: null,
    });
    await openArrange();
    fireEvent.click(screen.getByRole('button', { name: 'Move up: Get it right the first time' }));
    await waitFor(() => expect(document.querySelector('.bv-arrange-preview')?.textContent).toMatch(/would also shift other notes/));
    expect(screen.queryByRole('button', { name: 'Move here' })).toBeNull();
    expect(principleTitles()).toEqual(['Function over form', 'Get it right the first time', 'Private spaces can be small']);
  });

  it('links each chapter to its unplaced notes in the Notebox', async () => {
    await openArrange();
    fireEvent.click(await screen.findByRole('button', { name: '2 unplaced notes tagged #budget' }));
    expect(setViewMock).toHaveBeenCalledWith('unsorted');
    expect(useNoteboxCategoryFocusStore.getState()).toMatchObject({ category: 'budget', requestedScope: 'to_place' });
  });

  it('counts unplaced notes again after a move re-reads the book', async () => {
    await openArrange();
    await screen.findByRole('button', { name: '2 unplaced notes tagged #budget' });
    const notes = await arrangeTestBackend.call('list_notes', { visibility: 'active' }) as { id: string; sorted: boolean; categories: string[] }[];
    const unplacedBudgetNote = notes.find((note) => !note.sorted && note.categories.includes('budget'))!;
    await arrangeTestBackend.call('place_note', {
      id: unplacedBudgetNote.id, target: { kind: 'under_category', category: 'budget' }, addCategory: null,
    });
    fireEvent.click(screen.getByRole('button', { name: 'Move up: Private spaces can be small' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Move here' }));
    await screen.findByRole('button', { name: '1 unplaced note tagged #budget' });
  });
});

describe('Book View ▸ Completion log', () => {
  it('lists finished tasks by completion day, undated and cancelled apart', async () => {
    await arrangeTestBackend.call('set_note_workflow_status', {
      id: noteIdTitled('Driveway fibre-mix concrete'), status: 'cancelled', todayDate: '2026-12-10',
    });
    render(<BookView />);
    fireEvent.click(await screen.findByRole('button', { name: 'Completion log' }));
    const log = await screen.findByRole('region', { name: 'Completion log' });
    const groups = within(log).getAllByRole('heading').map((heading) => heading.textContent);
    expect(groups).toContain('Done, date not recorded');
    expect(groups[groups.length - 1]).toBe('Cancelled');
    expect(within(log).getByText('Book the blower-door test')).toBeTruthy();
    expect(within(log).getByText('Driveway fibre-mix concrete')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('region', { name: 'Completion log' })).toBeNull();
  });
});
