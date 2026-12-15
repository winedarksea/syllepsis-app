// An imported excerpt in the full Editor: which mode it opens in, its source line, the writer's own
// notes that link to it, and the annotation "Add my note" starts.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { EMPTY_READING_TRAIL } from '../lib/readingTrail';
import { forgetAllCreationSnapshots } from '../lib/newNoteCreationSnapshots';
import { useStore } from '../lib/store';
import { useToastStore } from '../lib/toastStore';
import type { CategoryListing, CreateNoteOptions, NoteBacklink, NoteDto, NoteScreenMode, SourceOrigin } from '../types';
import { Editor } from './Editor';
import { installLocalStorageStub, unlockedNote } from './editorTestFixtures';
import { privateCategoriesNotCopiedMessage } from './excerptAnnotation';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  createNote: vi.fn<(type: string, title: string, inheritFrom?: string, options?: CreateNoteOptions) => Promise<NoteDto>>(),
  requestDeletion: vi.fn<(id: string) => Promise<NoteDto>>(),
  noteBacklinks: vi.fn<(id: string) => Promise<NoteBacklink[]>>(),
}));

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../lib/api', () => ({
  api: {
    ...mocks,
    sidebarSummary: vi.fn(() => new Promise(() => {})),
    listNoteTitles: vi.fn(async () => []),
    listNotes: vi.fn(async () => []),
    noteEditingFinished: vi.fn(async () => {}),
    listCommentary: vi.fn(async () => []),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    bookOrder: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
  },
}));
vi.mock('../components/Icon', () => ({ Icon: () => null }));
vi.mock('./MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('./rail/EditorRail', () => ({ EditorRail: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/MarkdownRenderer', async () => {
  const { useEffect } = await import('react');
  return {
    MarkdownRenderer: function RenderedMarkdown({ markdown, onRendered }: { markdown: string; onRendered?: () => void }) {
      useEffect(() => { onRendered?.(); }, [onRendered]);
      return <div data-testid="read-body">{markdown}</div>;
    },
  };
});

// jsdom has no layout: Lexical scrolls a focused caret into view through Range geometry.
if (!('getBoundingClientRect' in Range.prototype)) {
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', { value: () => new DOMRect() });
}

const CHEN: SourceOrigin = { source_id: '01jf3k6w0000000000000000cd', title: 'Chen et al.', kind: 'pdf', page_start: 12, page_end: 13 };
const EXCERPT_ID = 'mounting-angle-01j0000000000000000000000a';
const ANNOTATION_ID = 'note-01j0000000000000000000000b';

function noteFrom(source: SourceOrigin | null, overrides: Partial<NoteDto> = {}): NoteDto {
  const note = unlockedNote({ id: EXCERPT_ID, title: 'Mounting angle', body: 'Quoted text.', ...overrides });
  return source ? { ...note, metadata: { ...note.metadata, origin: { source } } } : note;
}

let storedNotes: Map<string, NoteDto>;
const store = (...notes: NoteDto[]) => notes.forEach((note) => storedNotes.set(note.id, note));

function WorkspaceEditor() {
  const { view, editingNoteId, editingMode, editingModeIsDefault } = useStore();
  return view === 'editor' && editingNoteId
    ? <Editor noteId={editingNoteId} initialMode={editingMode} initialModeIsDefault={editingModeIsDefault} /> : null;
}

async function openExcerpt(mode?: NoteScreenMode) {
  render(<WorkspaceEditor />);
  act(() => useStore.getState().openEditor(EXCERPT_ID, mode));
  await screen.findByRole('textbox', { name: 'Note title' });
}

const shownMode = () => screen.getByRole('tab', { selected: true }).textContent;

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  forgetAllCreationSnapshots();
  useToastStore.getState().dismissAllToasts();
  storedNotes = new Map();
  store(noteFrom(CHEN));
  mocks.noteBacklinks.mockResolvedValue([]);
  mocks.getNote.mockImplementation(async (id) => {
    const note = storedNotes.get(id);
    if (!note) throw new Error(`note not found: ${id}`);
    return note;
  });
  mocks.updateNote.mockImplementation(async (note) => { store(note); return note; });
  mocks.requestDeletion.mockImplementation(async (id) => storedNotes.get(id)!);
  mocks.createNote.mockImplementation(async (_type, title, _inheritFrom, options) => {
    const created = unlockedNote({ id: ANNOTATION_ID, title, body: options?.body ?? '', categories: options?.categories ?? [] });
    store(created);
    return created;
  });
  useStore.setState({
    view: 'unsorted', editingNoteId: null, readingTrail: EMPTY_READING_TRAIL, editorFocusBodyRequest: null,
    pluginsLoaded: true, editorFocusMode: false, categories: [],
  });
});

describe('the mode an imported excerpt opens in', () => {
  it('is Read by default, with its source and page range on show and one read of the note', async () => {
    await openExcerpt();
    expect(shownMode()).toBe('Read');
    expect(screen.getByRole('button', { name: /^Source: Chen et al\. · PDF · pp\. 12–13/ })).toBeTruthy();
    expect(mocks.getNote).toHaveBeenCalledTimes(1);
  });

  it('is Edit when the opener asks for it', async () => {
    await openExcerpt('edit');
    expect(shownMode()).toBe('Edit');
  });

  it('leaves the writer\'s own notes in Edit, without the excerpt section', async () => {
    store(noteFrom(null));
    await openExcerpt();
    expect(shownMode()).toBe('Edit');
    fireEvent.click(screen.getByRole('tab', { name: 'Read' }));
    expect(screen.queryByRole('button', { name: 'Add my note' })).toBeNull();
    expect(mocks.noteBacklinks).not.toHaveBeenCalled();
  });

  it('offers no citation or annotation on a PIN-locked excerpt, even unlocked', async () => {
    store(noteFrom(CHEN, { pin_locked: true, unlocked: true }));
    await openExcerpt();
    expect(shownMode()).toBe('Read');
    expect(screen.queryByRole('region', { name: 'My notes on this excerpt' })).toBeNull();
  });
});

describe('my notes on an excerpt', () => {
  it('lists only linking notes that are the writer\'s own and not PIN-locked', async () => {
    const backlink = (id: string, title: string): NoteBacklink => ({ note_id: id, title, excerpt: `${title} text` });
    store(
      unlockedNote({ id: 'own', title: 'Elevation bias' }), noteFrom(CHEN, { id: 'other-excerpt' }),
      unlockedNote({ id: 'locked-since', title: 'Secret', pin_locked: true }),
    );
    mocks.noteBacklinks.mockResolvedValue([
      backlink('own', 'Elevation bias'), backlink('other-excerpt', 'Another excerpt'),
      backlink('locked-since', 'Secret'), backlink('gone', 'Gone'),
    ]);
    await openExcerpt();
    expect((await screen.findByRole('heading', { name: /^My notes/ })).textContent).toBe('My notes · 1 linked idea');
    expect(screen.getByText('Elevation bias text')).toBeTruthy();
    for (const absent of ['Another excerpt text', 'Secret text', 'Gone text']) expect(screen.queryByText(absent)).toBeNull();
  });
});

describe('Add my note', () => {
  const STARTING_BODY = `On [Chen et al., pp. 12–13](syllepsis://note/${EXCERPT_ID}): `;

  async function addMyNote() {
    await openExcerpt();
    fireEvent.click(screen.getByRole('button', { name: 'Add my note' }));
    await waitFor(() => expect(useStore.getState().editingNoteId).toBe(ANNOTATION_ID));
    await screen.findByPlaceholderText(/title/i);
    expect(shownMode()).toBe('Edit');
  }

  const goBack = () => fireEvent.click(screen.getByRole('button', { name: /^Back to/ }));

  it('creates one linked note in one write, with none of the source or categories', async () => {
    await addMyNote();
    expect(mocks.createNote.mock.calls).toEqual([['note', '', undefined, { body: STARTING_BODY }]]);
  });

  it('discards it untouched, and Back shows the excerpt again', async () => {
    await addMyNote();
    goBack();
    await waitFor(() => expect(useStore.getState().editingNoteId).toBe(EXCERPT_ID));
    expect(mocks.requestDeletion).toHaveBeenCalledWith(ANNOTATION_ID);
    expect(mocks.updateNote).not.toHaveBeenCalled();
  });

  it('keeps it once anything was typed', async () => {
    await addMyNote();
    fireEvent.change(screen.getByRole('textbox', { name: 'Note title' }), { target: { value: 'Elevation bias' } });
    goBack();
    await waitFor(() => expect(useStore.getState().editingNoteId).toBe(EXCERPT_ID));
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
    expect(storedNotes.get(ANNOTATION_ID)).toMatchObject({ title: 'Elevation bias', body: STARTING_BODY });
  });

  it('says when the excerpt was in a private category that the note is not in', async () => {
    const category = (name: string, overrides: Partial<CategoryListing> = {}): CategoryListing => (
      { name, long_name: name, heading_level: 1, hidden_in_lists: false, ...overrides }
    );
    useStore.setState({ categories: [category('vault', { exclude_from_search: true }), category('letters', { parent: 'vault' }), category('lab')] });
    store(noteFrom(CHEN, { categories: ['lab', 'letters'] }));
    await addMyNote();
    expect(useToastStore.getState().queuedToasts.map((toast) => toast.message)).toContain(privateCategoriesNotCopiedMessage(['letters']));
    expect(mocks.createNote.mock.calls[0][3]).toEqual({ body: STARTING_BODY });
  });
});
