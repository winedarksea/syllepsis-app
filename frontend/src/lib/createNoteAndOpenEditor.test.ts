import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from './api';
import { useStore } from './store';
import {
  createDrawingAndOpenEditor, createNoteAndOpenEditor, noteCreationIsInFlight,
} from './createNoteAndOpenEditor';
import type { NoteDto } from '../types';

vi.mock('./api', () => ({
  api: {
    createNote: vi.fn(),
    createDrawing: vi.fn(),
    importImageObject: vi.fn(),
  },
}));

const book = { name: 'A', path: '/books/a', book_id: 'book-1', open_warning: null };

function deferredNote() {
  let resolve!: (note: NoteDto) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<NoteDto>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

describe('createNoteAndOpenEditor', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useStore.getState().setBook(book);
  });

  it('creates once for rapid repeated calls and opens the note in Edit with body focus', async () => {
    const pending = deferredNote();
    vi.mocked(api.createNote).mockReturnValue(pending.promise);

    const first = createNoteAndOpenEditor('note', { classification: 'quote' });
    const second = createNoteAndOpenEditor('note', { classification: 'quote' });
    const drawing = createDrawingAndOpenEditor();
    expect(second).toBe(first);
    expect(drawing).toBe(first);
    expect(noteCreationIsInFlight()).toBe(true);

    pending.resolve({ id: 'new-note' } as NoteDto);
    await first;

    expect(api.createNote).toHaveBeenCalledTimes(1);
    expect(api.createNote).toHaveBeenCalledWith('note', '', undefined, { classification: 'quote' });
    expect(api.createDrawing).not.toHaveBeenCalled();
    const state = useStore.getState();
    expect(state.view).toBe('editor');
    expect(state.editingNoteId).toBe('new-note');
    expect(state.editingMode).toBe('edit');
    expect(state.editorFocusBodyRequest?.noteId).toBe('new-note');
    expect(noteCreationIsInFlight()).toBe(false);
  });

  it('passes no options without a classification, and allows a new creation after one settles', async () => {
    vi.mocked(api.createNote).mockResolvedValue({ id: 'a' } as NoteDto);
    await createNoteAndOpenEditor('table');
    await createNoteAndOpenEditor('table');
    expect(api.createNote).toHaveBeenCalledTimes(2);
    expect(api.createNote).toHaveBeenLastCalledWith('table', '', undefined, undefined);
  });

  it('propagates errors to the caller and releases the guard', async () => {
    vi.mocked(api.createNote).mockRejectedValueOnce(new Error('disk full'));
    await expect(createNoteAndOpenEditor()).rejects.toThrow('disk full');
    expect(noteCreationIsInFlight()).toBe(false);
    expect(useStore.getState().view).toBe('unsorted');
  });

  it('does not open the note when the book changed while it was being created', async () => {
    const pending = deferredNote();
    vi.mocked(api.createNote).mockReturnValue(pending.promise);
    const creation = createNoteAndOpenEditor();
    useStore.getState().setBook({ ...book, path: '/books/b' });
    pending.resolve({ id: 'old-book-note' } as NoteDto);
    await creation;
    expect(useStore.getState().editingNoteId).toBeNull();
    expect(useStore.getState().view).toBe('unsorted');
  });
});
