import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RelatedCarousel } from './RelatedCarousel';
import type { NoteEmbedded, RelatedNote } from '../types';

const mocks = vi.hoisted(() => ({
  relatedNotes: vi.fn<(id: string) => Promise<RelatedNote[]>>(),
}));
const listeners = vi.hoisted(() => new Map<string, (event: unknown) => void>());

vi.mock('../lib/api', () => ({ api: { relatedNotes: mocks.relatedNotes } }));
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

function emitNoteEmbedded(payload: NoteEmbedded) {
  const handler = listeners.get('note-embedded') as ((event: { payload: NoteEmbedded }) => void) | undefined;
  act(() => handler?.({ payload }));
}

/** Lets the mocked listen() registration and relatedNotes() promise settle. */
async function settle() {
  await act(async () => { await Promise.resolve(); });
}

describe('RelatedCarousel', () => {
  beforeEach(() => {
    mocks.relatedNotes.mockReset();
    mocks.relatedNotes.mockResolvedValue(RELATED_FIXTURE);
    useStore.setState({ book: { name: 'Open', path: '/books/open', open_warning: null } });
  });

  afterEach(() => {
    cleanup();
    listeners.clear();
    vi.useRealTimers();
    useStore.setState({ book: null });
  });

  it('shows the raw cosine, not the category-boosted ranking score', async () => {
    render(<RelatedCarousel noteId="n1" collapsed={false} />);
    expect(await screen.findByText('80%')).toBeTruthy();
    expect(screen.queryByText('100%')).toBeNull();
    expect(screen.getByTitle('80% similar')).toBeTruthy();
  });

  it('refetches at once when its own note is embedded', async () => {
    render(<RelatedCarousel noteId="n1" collapsed={false} />);
    await screen.findByText('80%');
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);

    emitNoteEmbedded({ book_root: '/books/open', note_id: 'n1' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
  });

  it('spaces out refetches for other notes being embedded', async () => {
    vi.useFakeTimers();
    render(<RelatedCarousel noteId="n1" collapsed={false} />);
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);

    // First embedding after mount: nothing refreshed recently, so it refetches at once.
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'other-1' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);

    // A burst inside the spacing window collapses into one trailing refetch.
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'other-2' });
    emitNoteEmbedded({ book_root: '/books/open', note_id: 'other-3' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);

    await act(async () => { vi.advanceTimersByTime(2000); });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(3);
  });

  it('ignores embeddings reported for another book', async () => {
    render(<RelatedCarousel noteId="n1" collapsed={false} />);
    await screen.findByText('80%');
    await settle();

    emitNoteEmbedded({ book_root: '/books/other', note_id: 'n1' });
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(1);
  });

  it('refetches after a note save', async () => {
    render(<RelatedCarousel noteId="n1" collapsed={false} />);
    await screen.findByText('80%');
    await settle();

    act(() => useStore.getState().bumpNoteSaved());
    await settle();
    expect(mocks.relatedNotes).toHaveBeenCalledTimes(2);
  });
});
