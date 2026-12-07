import { act, renderHook, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { NotesChangedExternally } from '../types';

type EventHandler = (event: { payload: NotesChangedExternally }) => void;
const listeners = vi.hoisted(() => new Map<string, (event: unknown) => void>());

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: unknown) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));

import { useStore } from './store';
import { NOTES_CHANGED_EXTERNALLY_EVENT, useNotesChangedExternally } from './useNotesChangedExternally';

function emit(payload: NotesChangedExternally) {
  const handler = listeners.get(NOTES_CHANGED_EXTERNALLY_EVENT) as EventHandler | undefined;
  act(() => handler?.({ payload }));
}

describe('useNotesChangedExternally', () => {
  afterEach(() => {
    listeners.clear();
    useStore.setState({ book: null });
  });

  it('passes on changes for the open book only', async () => {
    useStore.setState({ book: { name: 'Open', path: '/books/open', book_id: 'book-1', open_warning: null } });
    const onChange = vi.fn();
    renderHook(() => useNotesChangedExternally(onChange));
    await waitFor(() => expect(listeners.has(NOTES_CHANGED_EXTERNALLY_EVENT)).toBe(true));

    emit({ book_root: '/books/other', note_ids: ['note-a'], book_wide: false, config_changed: false });
    expect(onChange).not.toHaveBeenCalled();

    const change = { book_root: '/books/open', note_ids: ['note-a'], book_wide: false, config_changed: false };
    emit(change);
    expect(onChange).toHaveBeenCalledWith(change);
  });

  it('stops listening on unmount', async () => {
    useStore.setState({ book: { name: 'Open', path: '/books/open', book_id: 'book-1', open_warning: null } });
    const { unmount } = renderHook(() => useNotesChangedExternally(vi.fn()));
    await waitFor(() => expect(listeners.has(NOTES_CHANGED_EXTERNALLY_EVENT)).toBe(true));
    unmount();
    expect(listeners.has(NOTES_CHANGED_EXTERNALLY_EVENT)).toBe(false);
  });
});
