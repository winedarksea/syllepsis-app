import { act, renderHook, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { NoteEmbedded } from '../types';

type EventHandler = (event: { payload: NoteEmbedded }) => void;
const listeners = vi.hoisted(() => new Map<string, (event: unknown) => void>());

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: unknown) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));

import { useStore } from './store';
import { NOTE_EMBEDDED_EVENT, useNoteEmbedded } from './useNoteEmbedded';

function emit(payload: NoteEmbedded) {
  const handler = listeners.get(NOTE_EMBEDDED_EVENT) as EventHandler | undefined;
  act(() => handler?.({ payload }));
}

describe('useNoteEmbedded', () => {
  afterEach(() => {
    listeners.clear();
    useStore.setState({ book: null });
  });

  it('passes on embeddings in the open book only', async () => {
    useStore.setState({ book: { name: 'Open', path: '/books/open', book_id: 'book-1', open_warning: null } });
    const onEmbedded = vi.fn();
    renderHook(() => useNoteEmbedded(onEmbedded));
    await waitFor(() => expect(listeners.has(NOTE_EMBEDDED_EVENT)).toBe(true));

    emit({ book_root: '/books/other', note_id: 'note-a' });
    expect(onEmbedded).not.toHaveBeenCalled();

    const embedded = { book_root: '/books/open', note_id: 'note-a' };
    emit(embedded);
    expect(onEmbedded).toHaveBeenCalledWith(embedded);
  });

  it('does not listen while no book is open', () => {
    renderHook(() => useNoteEmbedded(vi.fn()));
    expect(listeners.has(NOTE_EMBEDDED_EVENT)).toBe(false);
  });

  it('stops listening on unmount', async () => {
    useStore.setState({ book: { name: 'Open', path: '/books/open', book_id: 'book-1', open_warning: null } });
    const { unmount } = renderHook(() => useNoteEmbedded(vi.fn()));
    await waitFor(() => expect(listeners.has(NOTE_EMBEDDED_EVENT)).toBe(true));
    unmount();
    expect(listeners.has(NOTE_EMBEDDED_EVENT)).toBe(false);
  });
});
