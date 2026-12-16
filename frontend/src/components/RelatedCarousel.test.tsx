import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RelatedCarousel } from './RelatedCarousel';
import { createSecondaryLoadQueue } from '../editor/useDeferredNoteSecondaryLoads';
import type { NoteEmbedded, RelatedNote } from '../types';

const mocks = vi.hoisted(() => ({
  relatedNotes: vi.fn<(id: string) => Promise<RelatedNote[]>>(),
  getNote: vi.fn(() => new Promise<never>(() => {})),
}));
const listeners = vi.hoisted(() => new Map<string, (event: unknown) => void>());

vi.mock('../lib/api', () => ({ api: { relatedNotes: mocks.relatedNotes, getNote: mocks.getNote } }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: unknown) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));

import { useStore } from '../lib/store';

const RELATED_FIXTURE: RelatedNote[] = [{
  note_id: 'n2',
  title: 'Compost guide',
  summary: '',
  categories: ['garden'],
  similarity: 1,
  raw_similarity: 0.8,
  shares_category: true,
}];

const SPACING_MS = 2000;

function emitNoteEmbedded(payload: NoteEmbedded) {
  const handler = listeners.get('note-embedded') as ((event: { payload: NoteEmbedded }) => void) | undefined;
  act(() => handler?.({ payload }));
}

/** Lets the mocked listen() registration and relatedNotes() promise settle. */
async function settle() {
  await act(async () => { await Promise.resolve(); });
}

async function advancePastSpacing() {
  await act(async () => { vi.advanceTimersByTime(SPACING_MS); });
  await settle();
}

describe('RelatedCarousel', () => {
  beforeEach(() => {
    mocks.relatedNotes.mockReset();
    mocks.relatedNotes.mockResolvedValue(RELATED_FIXTURE);
    useStore.setState({ book: { name: 'Open', path: '/books/open', book_id: 'book-1', open_warning: null } });
  });

  afterEach(() => {
    cleanup();
    listeners.clear();
    vi.useRealTimers();
    useStore.setState({ book: null });
  });

  it('says why a note is related, with the raw cosine (not the boosted score) as its tooltip', async () => {
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    expect(await screen.findByText('Shares #garden')).toBeTruthy();
    expect(screen.getByTitle('80% similar')).toBeTruthy();
  });

  it('a card opens a peek of the note instead of switching the editor to it', async () => {
    useStore.setState({ view: 'editor', editingNoteId: 'n1' });
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    fireEvent.click(await screen.findByTitle('80% similar'));

    expect(await screen.findByRole('dialog', { name: 'Compost guide' })).toBeTruthy();
    expect(mocks.getNote).toHaveBeenCalledWith('n2');
    expect(useStore.getState().editingNoteId).toBe('n1');
  });

  it('hidden while typing keeps the list and an open peek, with no refetch on return', async () => {
    const { container, rerender } = render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    fireEvent.click(await screen.findByTitle('80% similar'));
    await screen.findByRole('dialog', { name: 'Compost guide' });

    rerender(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} hidden />);
    expect((container.querySelector('.rc-root') as HTMLElement).hidden).toBe(true);
    expect(screen.getByRole('dialog', { name: 'Compost guide' })).toBeTruthy();

    rerender(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    expect((container.querySelector('.rc-root') as HTMLElement).hidden).toBe(false);
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);
  });

  it('refreshes for its own embedding within the spacing window, not sooner', async () => {
    vi.useFakeTimers();
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);

    // The mount query was just run, so the own embed is queued for the window's end.
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'n1' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);

    await advancePastSpacing();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
  });

  it('refreshes at once for an embedding once the window has passed', async () => {
    vi.useFakeTimers();
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await settle();
    await advancePastSpacing();

    emitNoteEmbedded({ book_root: '/books/open', note_id: 'n1' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
  });

  it('collapses a burst of embeddings into one query per window', async () => {
    vi.useFakeTimers();
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await settle();

    emitNoteEmbedded({ book_root: '/books/open', note_id: 'other-1' });
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'other-2' });
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'n1' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);

    await advancePastSpacing();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
  });

  it('ignores embeddings reported for another book', async () => {
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await screen.findByTitle('80% similar');
    await settle();

    emitNoteEmbedded({ book_root: '/books/other', note_id: 'n1' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);
  });

  it('refreshes after a note save, and a save burst costs one query per window', async () => {
    vi.useFakeTimers();
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await settle();

    act(() => useStore.getState().bumpNoteSaved('n1'));
    act(() => useStore.getState().bumpNoteSaved('n1'));
    act(() => useStore.getState().bumpNoteSaved('n1'));
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);

    await advancePastSpacing();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
  });

  it('ignores a save for another note (the previous note after Prev/Next)', async () => {
    vi.useFakeTimers();
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await settle();

    act(() => useStore.getState().bumpNoteSaved('previous-note'));
    await advancePastSpacing();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);
  });

  it('waits while the editor queue is not ready, then fetches through it', async () => {
    const { rerender } = render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} secondaryLoadQueue={null} />);
    await settle();
    expect(mocks.relatedNotes).not.toHaveBeenCalled();
    expect(screen.getByText('Finding related notes…')).toBeTruthy();

    const queue = createSecondaryLoadQueue();
    rerender(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} secondaryLoadQueue={queue} />);
    await screen.findByTitle('80% similar');
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);
  });

  it('keeps the cards from the last good query when a refresh fails', async () => {
    vi.useFakeTimers();
    render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await settle();
    expect(screen.getByTitle('80% similar')).toBeTruthy();

    mocks.relatedNotes.mockRejectedValueOnce(new Error('transient'));
    act(() => useStore.getState().bumpNoteSaved('n1'));
    await advancePastSpacing();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
    expect(screen.getByTitle('80% similar')).toBeTruthy();
  });

  it('drops a queued refresh when the note changes', async () => {
    vi.useFakeTimers();
    const { rerender } = render(<RelatedCarousel noteId="n1" noteCategories={['garden']} collapsed={false} />);
    await settle();
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'other-1' });

    rerender(<RelatedCarousel noteId="n2" noteCategories={['garden']} collapsed={false} />);
    await settle();
    expect(mocks.relatedNotes).toHaveBeenLastCalledWith('n2');
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);

    await advancePastSpacing();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
  });
});
