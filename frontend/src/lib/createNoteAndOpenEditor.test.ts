import { beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from './api';
import { captureCategoryOf } from './categoryCaptures';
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

  it('creates once for rapid identical calls and opens the note in Edit with body focus', async () => {
    const pending = deferredNote();
    vi.mocked(api.createNote).mockReturnValue(pending.promise);

    const first = createNoteAndOpenEditor('note', { classification: 'quote' });
    const second = createNoteAndOpenEditor('note', { classification: 'quote' });
    expect(second).toBe(first);
    expect(noteCreationIsInFlight()).toBe(true);

    pending.resolve({ id: 'new-note' } as NoteDto);
    await first;

    expect(api.createNote).toHaveBeenCalledTimes(1);
    expect(api.createNote).toHaveBeenCalledWith('note', '', undefined, { classification: 'quote' });
    const state = useStore.getState();
    expect(state.view).toBe('editor');
    expect(state.editingNoteId).toBe('new-note');
    expect(state.editingMode).toBe('edit');
    expect(state.editorFocusBodyRequest?.noteId).toBe('new-note');
    expect(noteCreationIsInFlight()).toBe(false);
  });

  it('saves a starting body in the same write', async () => {
    vi.mocked(api.createNote).mockResolvedValue({ id: 'annotation' } as NoteDto);
    await createNoteAndOpenEditor('note', { body: 'On a source: ' });
    expect(api.createNote).toHaveBeenCalledWith('note', '', undefined, { body: 'On a source: ' });
  });

  it('runs a different request after the in-flight one settles instead of dropping it', async () => {
    const pendingNote = deferredNote();
    vi.mocked(api.createNote).mockReturnValue(pendingNote.promise);
    vi.mocked(api.createDrawing).mockResolvedValue({ id: 'new-drawing' } as NoteDto);

    const note = createNoteAndOpenEditor('note', { classification: 'note' });
    const quote = createNoteAndOpenEditor('note', { classification: 'quote' });
    const drawing = createDrawingAndOpenEditor();
    expect(drawing).not.toBe(note);
    expect(quote).not.toBe(note);
    await Promise.resolve();
    expect(api.createDrawing).not.toHaveBeenCalled();

    pendingNote.resolve({ id: 'new-note' } as NoteDto);
    await expect(note).resolves.toEqual({ id: 'new-note' });
    await expect(drawing).resolves.toEqual({ id: 'new-drawing' });
    await quote;
    expect(api.createNote).toHaveBeenCalledTimes(2);
    expect(api.createDrawing).toHaveBeenCalledTimes(1);
    expect(useStore.getState().editingNoteId).toBe('new-drawing');
    expect(noteCreationIsInFlight()).toBe(false);
  });

  it('a synchronous throw rejects that call and leaves the queue usable', async () => {
    vi.mocked(api.createNote).mockImplementationOnce(() => { throw new Error('no backend'); });
    await expect(createNoteAndOpenEditor()).rejects.toThrow('no backend');
    expect(noteCreationIsInFlight()).toBe(false);

    vi.mocked(api.createNote).mockResolvedValueOnce({ id: 'after-throw' } as NoteDto);
    await expect(createNoteAndOpenEditor()).resolves.toEqual({ id: 'after-throw' });
    expect(useStore.getState().editingNoteId).toBe('after-throw');
  });

  it('files the note under the category in the one create call, and keeps that request apart', async () => {
    useStore.getState().setActiveCategory('analysis');
    vi.mocked(api.createNote).mockImplementation(async (_type, _title, _inherit, options) => (
      { id: options?.categories ? `in-${options.categories[0]}` : 'plain' } as NoteDto
    ));
    const inAnalysis = createNoteAndOpenEditor('note', { category: 'analysis' });
    const inAnalysisAgain = createNoteAndOpenEditor('note', { category: 'analysis' });
    const inMethods = createNoteAndOpenEditor('note', { category: 'methods' });
    const plain = createNoteAndOpenEditor('note');
    expect(inAnalysisAgain).toBe(inAnalysis);
    await Promise.all([inAnalysis, inMethods, plain]);

    expect(vi.mocked(api.createNote).mock.calls).toEqual([
      ['note', '', undefined, { categories: ['analysis'] }],
      ['note', '', undefined, { categories: ['methods'] }],
      // Never inferred from the category last viewed.
      ['note', '', undefined, undefined],
    ]);
    expect(captureCategoryOf('in-analysis')).toBe('analysis');
    expect(captureCategoryOf('plain')).toBeNull();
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
