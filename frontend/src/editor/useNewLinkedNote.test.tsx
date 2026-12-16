import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import type { NoteDto } from '../types';
import { unlockedNote } from './editorTestFixtures';
import { newLinkedNoteOf } from './linkedNoteReturns';
import type { NoteLinkInsertionTarget } from './noteLinkInsertion';
import { newLinkedNoteDisabledReason, suggestedCategoryForLinkedNote, useNewLinkedNote } from './useNewLinkedNote';

const mocks = vi.hoisted(() => ({ createNote: vi.fn<(...args: unknown[]) => Promise<unknown>>() }));
vi.mock('../lib/api', () => ({ api: mocks }));

const PARENT = unlockedNote({ id: 'parent', title: 'Head movement', body: 'Text', categories: ['analysis', 'trials'] });

/** Records the order in which the steps ran. */
function startFrom(parent: NoteDto, { saves = [true, true], linkIsPlaced = true } = {}) {
  const steps: string[] = [];
  const saveResults = [...saves];
  mocks.createNote.mockImplementation(async () => {
    steps.push('create');
    return { ...unlockedNote({ id: 'child', title: '' }) };
  });
  const target: NoteLinkInsertionTarget = {
    restoreCaret: () => { steps.push('restore caret'); },
    insertNoteLink: (link) => { steps.push(`link ${link.noteId}`); return linkIsPlaced; },
  };
  const { result } = renderHook(() => useNewLinkedNote({
    readNote: () => parent,
    saveNote: async () => { steps.push('save'); return saveResults.shift() ?? true; },
  }));
  return { steps, start: () => act(() => result.current(target)) };
}

beforeEach(() => {
  useStore.setState({ view: 'editor', editingNoteId: PARENT.id });
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  useToastStore.setState({ queuedToasts: [] });
});

describe('new linked note', () => {
  it('saves, creates, links and saves again before the new note opens', async () => {
    const { steps, start } = startFrom(PARENT);
    await start();
    expect(steps).toEqual(['save', 'create', 'link child', 'save']);
    expect(mocks.createNote).toHaveBeenCalledWith('note', '', undefined, { categories: ['analysis'] });
    expect(useStore.getState().editingNoteId).toBe('child');
    expect(newLinkedNoteOf(PARENT.id)).toBe('child');
  });

  it('makes nothing when this note cannot be saved', async () => {
    const { steps, start } = startFrom(PARENT, { saves: [false] });
    await start();
    expect(steps).toEqual(['save', 'restore caret']);
    expect(useStore.getState().editingNoteId).toBe(PARENT.id);
  });

  it('stays here when the link could not be saved or placed', async () => {
    const unsaved = startFrom(PARENT, { saves: [true, false] });
    await unsaved.start();
    expect(useStore.getState().editingNoteId).toBe(PARENT.id);

    const unplaced = startFrom(PARENT, { linkIsPlaced: false });
    await unplaced.start();
    expect(unplaced.steps).toEqual(['save', 'create', 'link child']);
    expect(useStore.getState().editingNoteId).toBe(PARENT.id);
    expect(useToastStore.getState().queuedToasts[0]?.action?.label).toBe('Open');
  });

  it('suggests a category that hides this note before any other, and refuses locked notes', () => {
    expect(suggestedCategoryForLinkedNote(PARENT)).toBe('analysis');
    expect(suggestedCategoryForLinkedNote({ ...PARENT, hidden_by_categories: ['trials'] })).toBe('trials');
    expect(suggestedCategoryForLinkedNote({ ...PARENT, categories: [] })).toBeUndefined();
    expect(newLinkedNoteDisabledReason(PARENT)).toBeNull();
    expect(newLinkedNoteDisabledReason({ ...PARENT, pin_locked: true })).toMatch(/PIN-locked/);
  });
});
