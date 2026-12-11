// Back from the editor: the Notebox shows the list it held at once, refetches nothing when
// nothing changed, and after a save shows the saved note then revalidates once idle.

import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import type { BookInfo, NoteDto } from '../types';
import { UnsortedQueue } from './UnsortedQueue';
import { unlockedNote } from '../editor/editorTestFixtures';
import { dropHeldListView, peekHeldListView, recordNoteSavedWhileListHeld } from '../lib/heldListViewStore';
import { recordInvokedCommand } from '../lib/ipcWriteRevision';
import { DEFERRED_REVALIDATION_DELAY_MS } from '../lib/bookChangeMarks';

vi.mock('../lib/api', () => ({
  LIST_BODY_PREVIEW_MAX_CHARS: 240,
  api: {
    listNotePreviews: vi.fn(),
    sidebarSummary: vi.fn(),
    getBookConfig: vi.fn(async () => ({ search: { placement_suggestion_batch_limit: 100 } })),
  },
}));

vi.mock('../lib/placementApi', () => ({
  placementApi: { placementSuggestions: vi.fn(async () => []) },
}));

const NOTE: NoteDto = unlockedNote({ id: 'note-a', title: 'First title', sorted: false, body: 'body' });

beforeEach(() => {
  dropHeldListView();
  useStore.setState({ view: 'unsorted', book: { path: '/books/open' } as BookInfo });
  vi.mocked(api.listNotePreviews).mockReset();
  vi.mocked(api.listNotePreviews).mockResolvedValue([NOTE]);
});

afterEach(() => {
  cleanup();
});

async function openThenLeaveNotebox() {
  const view = render(<UnsortedQueue />);
  expect(await screen.findByText('First title')).toBeTruthy();
  view.unmount();
}

describe('UnsortedQueue held across an editor visit', () => {
  it('shows the held list on return without refetching when nothing changed', async () => {
    await openThenLeaveNotebox();
    expect(api.listNotePreviews).toHaveBeenCalledTimes(1);

    render(<UnsortedQueue />);
    expect(screen.getByText('First title')).toBeTruthy();
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, DEFERRED_REVALIDATION_DELAY_MS + 100));
    });
    expect(api.listNotePreviews).toHaveBeenCalledTimes(1);
  });

  it('restores the selected scope, filters, sort, and scroll position after opening a note', async () => {
    const view = render(<UnsortedQueue />);
    const note = await screen.findByText('First title');
    fireEvent.change(screen.getByLabelText('Note scope'), { target: { value: 'all' } });
    fireEvent.click(screen.getByRole('button', { name: 'Filter and sort' }));
    fireEvent.change(screen.getByLabelText('Classification'), { target: { value: 'note' } });
    fireEvent.change(screen.getByLabelText('Date field'), { target: { value: 'created' } });
    fireEvent.click(screen.getByRole('radio', { name: 'Earliest first' }));
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));

    const list = note.closest('.uq-list')!;
    list.scrollTop = 96;
    fireEvent.scroll(list);
    view.unmount();

    render(<UnsortedQueue />);
    expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Note scope' }).value).toBe('all');
    expect(screen.getByText('First title').closest('.uq-list')?.scrollTop).toBe(96);
    fireEvent.click(screen.getByRole('button', { name: 'Filter and sort, 1 active filter' }));
    expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Classification' }).value).toBe('note');
    expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Date field' }).value).toBe('created');
    expect(screen.getByRole('radio', { name: 'Earliest first', checked: true })).toBeTruthy();
    expect(api.listNotePreviews).toHaveBeenCalledTimes(1);
  });

  it('patches in the saved note at once, then revalidates', async () => {
    await openThenLeaveNotebox();
    recordInvokedCommand('update_note');
    recordNoteSavedWhileListHeld({ ...NOTE, title: 'Saved title' });

    render(<UnsortedQueue />);
    expect(screen.getByText('Saved title')).toBeTruthy();
    expect(api.listNotePreviews).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(api.listNotePreviews).toHaveBeenCalledTimes(2), {
      timeout: DEFERRED_REVALIDATION_DELAY_MS + 2000,
    });
  });

  it('keeps the list on screen while the revalidation reads', async () => {
    await openThenLeaveNotebox();
    recordInvokedCommand('update_note');
    let resolveRevalidation: (notes: NoteDto[]) => void = () => {};
    vi.mocked(api.listNotePreviews).mockImplementationOnce(() => new Promise((resolve) => { resolveRevalidation = resolve; }));

    render(<UnsortedQueue />);
    await waitFor(() => expect(api.listNotePreviews).toHaveBeenCalledTimes(2), {
      timeout: DEFERRED_REVALIDATION_DELAY_MS + 2000,
    });
    expect(screen.queryByText('Loading…')).toBeNull();
    expect(screen.getByText('First title')).toBeTruthy();
    await act(async () => { resolveRevalidation([{ ...NOTE, title: 'Revalidated title' }]); });
    expect(await screen.findByText('Revalidated title')).toBeTruthy();
  });

  it('stays marked changed when it unmounts before its revalidation ran', async () => {
    await openThenLeaveNotebox();
    recordInvokedCommand('update_note');

    // Back, then open another note before the deferred revalidation fires.
    const returned = render(<UnsortedQueue />);
    returned.unmount();

    expect(peekHeldListView('unsorted', 'notebox', '/books/open')?.changed).toBe(true);
    expect(api.listNotePreviews).toHaveBeenCalledTimes(1);
  });

  it('loads afresh after the held view was dropped (another view was visited)', async () => {
    await openThenLeaveNotebox();
    dropHeldListView();

    render(<UnsortedQueue />);
    expect(screen.getByText('Loading…')).toBeTruthy();
    await screen.findByText('First title');
    expect(api.listNotePreviews).toHaveBeenCalledTimes(2);
  });
});
