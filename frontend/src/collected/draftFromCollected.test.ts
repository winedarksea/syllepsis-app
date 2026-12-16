import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { CategoryListing, NoteDto } from '../types';

const api = vi.hoisted(() => ({
  allCategories: vi.fn(), resolveNoteLink: vi.fn(), getNote: vi.fn(), createNote: vi.fn(),
}));
vi.mock('../lib/api', () => ({ api }));

import { creationSnapshotOf } from '../lib/newNoteCreationSnapshots';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import { collectableNote, collectedPassage, JOURNAL_BODY } from './collectedNotesTestFixtures';
import { addCollectedEntry, setCollectedQuestion, useCollectedNotesStore } from './collectedNotesStore';
import { NOTE_NOT_COLLECTED_MESSAGE, toggleCollected } from './collectNote';
import { draftFromCollectedNotes } from './draftFromCollected';

const BOOK = { name: 'A', path: '/books/a', book_id: 'a', open_warning: null };

function stubBook(notes: NoteDto[], categories: Partial<CategoryListing>[] = []) {
  const notesById = new Map(notes.map((note) => [note.id, note]));
  api.allCategories.mockResolvedValue(categories);
  api.resolveNoteLink.mockImplementation(async (id: string) => (notesById.has(id) ? id : null));
  api.getNote.mockImplementation(async (id: string) => notesById.get(id) ?? Promise.reject(new Error(`not found: ${id}`)));
}

const draftedBody = () => api.createNote.mock.calls[0][3].body as string;

describe('drafting from collected notes', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useToastStore.getState().dismissAllToasts();
    useStore.getState().closeBook();
    useStore.getState().setBook(BOOK);
    api.createNote.mockResolvedValue(collectableNote('draft', ''));
  });

  it('writes one note with the links in order, a section link where it is safe, and keeps the list', async () => {
    stubBook([collectableNote('method', 'Method'), collectableNote('journal', 'Journal', { body: JOURNAL_BODY })]);
    addCollectedEntry({ noteId: 'method', origin: 'graph' });
    addCollectedEntry({ noteId: 'journal', origin: 'search', passage: collectedPassage() });
    setCollectedQuestion(' What explains the bias? ');
    await draftFromCollectedNotes();

    expect(api.createNote).toHaveBeenCalledTimes(1);
    expect(api.createNote).toHaveBeenCalledWith('note', 'What explains the bias?', undefined, {
      body: '\n## Collected notes\n\n[Method](syllepsis://note/method)\n\n[Journal › Trial 17](syllepsis://note/journal#trial-17)',
    });
    expect(useStore.getState()).toMatchObject({ view: 'editor', editingNoteId: 'draft', editorFocusBodyRequest: { caretAt: 'start' } });
    expect(useCollectedNotesStore.getState().entries).toHaveLength(2);
    // No snapshot: leaving the draft as it is must not move it to Trash.
    expect(creationSnapshotOf('draft')).toBeNull();
  });

  it('lists imported sources apart from the writer’s own notes, with their page', async () => {
    const source = { source_id: 'blauert', title: 'Blauert [1997]', kind: 'pdf', page_start: 12, page_end: 12 };
    stubBook([
      collectableNote('cues', 'Elevation cues', { metadata: { dates: {}, origin: { source } } } as unknown as Partial<NoteDto>),
      collectableNote('method', 'Method'),
    ]);
    addCollectedEntry({ noteId: 'cues', origin: 'search' });
    addCollectedEntry({ noteId: 'method', origin: 'graph' });
    await draftFromCollectedNotes();
    expect(draftedBody()).toBe('\n## My notes\n\n[Method](syllepsis://note/method)\n\n## Sources\n\n[Elevation cues](syllepsis://note/cues) (Blauert \\[1997\\], p. 12)');
  });

  it('links the whole note when the heading repeats', async () => {
    stubBook([collectableNote('journal', 'Journal', { body: `${JOURNAL_BODY}\n\n## Trial 17\n\nAgain.` })]);
    addCollectedEntry({ noteId: 'journal', origin: 'search', passage: collectedPassage() });
    await draftFromCollectedNotes();
    expect(draftedBody()).toContain('[Journal](syllepsis://note/journal)');
  });

  it('names the section as the note reads now, with a cloze added since masked', async () => {
    stubBook([collectableNote('journal', 'Journal', { body: JOURNAL_BODY.replace('## Trial 17', '## Trial ||17||') })]);
    addCollectedEntry({ noteId: 'journal', origin: 'search', passage: collectedPassage() });
    await draftFromCollectedNotes();
    expect(draftedBody()).toContain('[Journal › Trial …](syllepsis://note/journal#trial-17)');
  });

  it('puts no category on the draft through a tag in a title', async () => {
    stubBook([collectableNote('wall', 'Wall #insulation in C#')]);
    addCollectedEntry({ noteId: 'wall', origin: 'related' });
    await draftFromCollectedNotes();
    expect(draftedBody()).toContain('[Wall insulation in C#](');
  });

  const lifecycle = (flags: object) => ({ metadata: { dates: {}, lifecycle: flags } } as unknown as Partial<NoteDto>);
  it.each<[string, Partial<NoteDto>]>([
    ['PIN-locked', { pin_locked: true }],
    ['unlocked for now', { pin_locked: true, unlocked: true, body: 'secret' }],
    ['hidden', lifecycle({ hidden: true })],
    ['kept out of search', lifecycle({ exclude_from_search: true })],
    ['trashed', lifecycle({ marked_for_deletion_at: '2026-12-15T00:00:00Z' })],
    ['merged', lifecycle({ merged_into: 'other' })],
    ['hidden by its category', { hidden_by_categories: ['private'] }],
    ['kept out of search by a parent category', { categories: ['child'] }],
  ])('leaves out a note that is %s, without naming it', async (_state, overrides) => {
    stubBook(
      [collectableNote('open', 'Open note'), collectableNote('private', 'Private title', overrides)],
      [{ name: 'child', parent: 'parent' }, { name: 'parent', exclude_from_search: true }],
    );
    addCollectedEntry({ noteId: 'private', origin: 'search' });
    addCollectedEntry({ noteId: 'open', origin: 'search' });
    const load = await draftFromCollectedNotes();
    expect(load.leftOutKeys).toEqual(['private']);
    expect(draftedBody()).not.toContain('Private title');
    const [toast] = useToastStore.getState().queuedToasts;
    expect(toast.message).toBe('Drafted with 1 link. Left out 1 collected note that can’t be used now.');
  });

  it('leaves out a note merged into another one, and writes nothing when no note is left', async () => {
    stubBook([collectableNote('target', 'Target')]);
    api.resolveNoteLink.mockResolvedValue('target');
    addCollectedEntry({ noteId: 'source', origin: 'search' });
    expect((await draftFromCollectedNotes()).available).toEqual([]);
    expect(api.createNote).not.toHaveBeenCalled();
  });

  it('refuses to draft when the categories cannot be read', async () => {
    stubBook([collectableNote('open', 'Open note')]);
    api.allCategories.mockRejectedValue(new Error('disk'));
    addCollectedEntry({ noteId: 'open', origin: 'search' });
    await expect(draftFromCollectedNotes()).rejects.toThrow('disk');
    expect(api.createNote).not.toHaveBeenCalled();
  });

  it('takes a private note back off the list as it is collected, and says why without its title', async () => {
    stubBook([collectableNote('private', 'Private title', lifecycle({ exclude_from_search: true }))]);
    toggleCollected({ noteId: 'private', origin: 'graph' });
    await vi.waitFor(() => expect(useToastStore.getState().queuedToasts[0]?.message).toBe(NOTE_NOT_COLLECTED_MESSAGE));
    expect(useCollectedNotesStore.getState().entries).toEqual([]);
  });
});
