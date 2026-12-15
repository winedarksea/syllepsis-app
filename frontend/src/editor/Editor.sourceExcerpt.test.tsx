// An imported excerpt in the full Editor: which mode it opens in, its source line, the writer's own
// notes that link to it, and the annotation "Add my note" starts.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { $isLinkNode } from '@lexical/link';
import { $createTextNode, $getRoot, type LexicalEditor, type ParagraphNode } from 'lexical';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useConfirmDialogStore } from '../lib/confirmDialogStore';
import { EMPTY_READING_TRAIL } from '../lib/readingTrail';
import { forgetAllCreationSnapshots } from '../lib/newNoteCreationSnapshots';
import { useStore } from '../lib/store';
import type { CategoryListing, CreateNoteOptions, Lifecycle, NoteBacklink, NoteDto, NoteScreenMode, SourceOrigin } from '../types';
import { Editor } from './Editor';
import { installLocalStorageStub, unlockedNote } from './editorTestFixtures';
import { OWN_NOTES_SHOWN_PER_LOAD } from './useOwnNotesLinkingHere';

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
  useConfirmDialogStore.getState().cancelAllPendingRequests();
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

  it('reads only until it has enough own notes to show, and Show more reads the rest', async () => {
    const ownNoteCount = OWN_NOTES_SHOWN_PER_LOAD * 2 - 5;
    const ids = Array.from({ length: ownNoteCount }, (_, index) => `own-${index}`);
    store(...ids.map((id) => unlockedNote({ id, title: `Idea ${id}` })));
    mocks.noteBacklinks.mockResolvedValue(ids.map((id) => ({ note_id: id, title: `Idea ${id}`, excerpt: id })));
    await openExcerpt();
    const heading = () => screen.findByRole('heading', { name: /^My notes/ });
    expect((await heading()).textContent).toBe(`My notes · ${OWN_NOTES_SHOWN_PER_LOAD}+ linked ideas`);
    expect(mocks.getNote.mock.calls.filter(([id]) => id !== EXCERPT_ID)).toHaveLength(OWN_NOTES_SHOWN_PER_LOAD);
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Show more' })));
    expect((await heading()).textContent).toBe(`My notes · ${ownNoteCount} linked ideas`);
    expect(screen.queryByRole('button', { name: 'Show more' })).toBeNull();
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

  /** The annotation's live Lexical editor, once its starting body is in. */
  async function annotationBodyEditor(): Promise<LexicalEditor> {
    const bodyEditor = () => (document.querySelector('[data-lexical-editor]') as { __lexicalEditor?: LexicalEditor } | null)?.__lexicalEditor;
    await waitFor(() => expect(bodyEditor()?.read(() => $getRoot().getTextContent())).toBe('On Chen et al., pp. 12–13: '));
    return bodyEditor()!;
  }
  const editBody = (editor: LexicalEditor, edit: () => void) => act(async () => { editor.update(edit); });
  const firstParagraph = () => $getRoot().getFirstChildOrThrow<ParagraphNode>();
  const linkText = () => firstParagraph().getAllTextNodes().find((node) => $isLinkNode(node.getParent()))!;

  const EDITS: { name: string; edit: (editor: LexicalEditor) => Promise<void>; savedBody: string }[] = [
    {
      name: 'text typed before the link',
      edit: (editor) => editBody(editor, () => { firstParagraph().splice(0, 0, [$createTextNode('I doubt this. ')]); }),
      savedBody: `I doubt this. ${STARTING_BODY}`,
    },
    {
      name: 'the link\'s text edited',
      edit: (editor) => editBody(editor, () => { linkText().setTextContent('Chen, the 2024 trial'); }),
      savedBody: `On [Chen, the 2024 trial](syllepsis://note/${EXCERPT_ID}): `,
    },
    {
      name: 'the link deleted and other text left',
      edit: (editor) => editBody(editor, () => { firstParagraph().clear().append($createTextNode('My own point')); }),
      savedBody: 'My own point',
    },
  ];
  const LEAVING: { name: string; leave: () => void }[] = [
    { name: 'Back', leave: goBack },
    { name: 'opening another view', leave: () => act(() => useStore.setState({ view: 'unsorted', editingNoteId: null })) },
  ];

  it.each(EDITS.flatMap((edit) => LEAVING.map((leaving) => ({ ...edit, ...leaving, edited: edit.name }))))(
    'keeps and saves $edited, left at once by $name', async ({ edit, leave, savedBody }) => {
      await addMyNote();
      await edit(await annotationBodyEditor());
      leave();
      await waitFor(() => expect(storedNotes.get(ANNOTATION_ID)?.body).toBe(savedBody));
      await waitFor(() => expect(useStore.getState().editingNoteId).not.toBe(ANNOTATION_ID));
      expect(mocks.requestDeletion).not.toHaveBeenCalled();
    },
  );

  it.each(LEAVING)('keeps the note when text was typed and deleted again, left by $name', async ({ leave }) => {
    await addMyNote();
    const editor = await annotationBodyEditor();
    const textAfterLink = () => firstParagraph().getAllTextNodes().at(-1)!;
    await editBody(editor, () => { textAfterLink().setTextContent(': A thought'); });
    await editBody(editor, () => { textAfterLink().setTextContent(': '); });
    leave();
    await waitFor(() => expect(useStore.getState().editingNoteId).not.toBe(ANNOTATION_ID));
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(mocks.requestDeletion).not.toHaveBeenCalled();
    expect(storedNotes.get(ANNOTATION_ID)?.body).toBe(STARTING_BODY);
  });
});

describe('Add my note on a private excerpt', () => {
  const category = (name: string, overrides: Partial<CategoryListing> = {}): CategoryListing => (
    { name, long_name: name, heading_level: 1, hidden_in_lists: false, ...overrides }
  );
  const withLifecycle = (lifecycle: Lifecycle): NoteDto => {
    const excerpt = noteFrom(CHEN);
    return { ...excerpt, metadata: { ...excerpt.metadata, lifecycle } };
  };
  const questionAsked = () => useConfirmDialogStore.getState().pendingRequests[0];

  it.each([
    ['in a category under a private one', () => noteFrom(CHEN, { categories: ['lab', 'letters'] }), 'in #letters'],
    ['in a category that hides its notes', () => noteFrom(CHEN, { categories: ['lab'], hidden_by_categories: ['lab'] }), 'in #lab'],
    ['hidden itself', () => withLifecycle({ hidden: true }), 'hidden'],
    ['kept out of search and publishing', () => withLifecycle({ exclude_from_search: true, exclude_from_publish: true }),
      'kept out of search, kept out of publishing'],
  ])('asks before anything is written when the excerpt is %s', async (_, excerpt, reason) => {
    useStore.setState({ categories: [category('vault', { exclude_from_search: true }), category('letters', { parent: 'vault' }), category('lab')] });
    store(excerpt());
    await openExcerpt();
    const addButton = screen.getByRole('button', { name: 'Add my note' });
    fireEvent.click(addButton);
    expect(questionAsked().message).toBe(`This excerpt is private (${reason}). Your new note will name its source, `
      + '“Chen et al., pp. 12–13”, and will not be private. You can make it private afterwards, under Privacy in its details.');

    await act(async () => useConfirmDialogStore.getState().answerRequest(questionAsked().requestId, null));
    expect(mocks.createNote).not.toHaveBeenCalled();
    expect(useStore.getState().editingNoteId).toBe(EXCERPT_ID);

    fireEvent.click(addButton);
    await act(async () => useConfirmDialogStore.getState().answerRequest(questionAsked().requestId, true));
    await waitFor(() => expect(useStore.getState().editingNoteId).toBe(ANNOTATION_ID));
    expect(mocks.createNote).toHaveBeenCalledTimes(1);
  });
});
