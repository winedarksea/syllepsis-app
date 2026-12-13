// Full-Editor tests for the create → type → save loop: body focus for a new note, the save
// status, Cmd/Ctrl+S and Cmd/Ctrl+F through the shortcut registry, and the named Back button.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { $getSelection, $isRangeSelection, type LexicalEditor } from 'lexical';
import { Editor } from './Editor';
import { useStore, type View } from '../lib/store';
import { EMPTY_READING_TRAIL, type ReadingTrail } from '../lib/readingTrail';
import { formatShortcutForTooltip, APP_SHORTCUTS } from '../lib/appShortcuts';
import type { NoteDto } from '../types';
import {
  BEFORE_AUTOSAVE_WAIT_OPTIONS, deferred, installLocalStorageStub, pressModifierShortcut, unlockedNote,
} from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<() => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  saveTableData: vi.fn<() => Promise<string>>(),
  resolveNoteLink: vi.fn<(noteId: string) => Promise<string | null>>(async (noteId) => noteId),
  lexicalEditorHolder: { editor: null as LexicalEditor | null },
}));

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));

vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    saveTableData: mocks.saveTableData,
    resolveNoteLink: mocks.resolveNoteLink,
    readTableData: vi.fn(async () => ({ rows: [['a', 'b']], csv_revision: 'revision-loaded' })),
    listNotes: vi.fn(async () => []),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    noteEditingFinished: vi.fn(async () => {}),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
  },
}));

// The seam that hands the live LexicalEditor to the test (see Editor.test.tsx).
vi.mock('@lexical/react/LexicalHistoryPlugin', async () => {
  const { useLexicalComposerContext } = await import('@lexical/react/LexicalComposerContext');
  return {
    HistoryPlugin: () => {
      const [editor] = useLexicalComposerContext();
      mocks.lexicalEditorHolder.editor = editor;
      return null;
    },
  };
});

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));
vi.mock('./MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

const NEW_NOTE = unlockedNote({ id: 'note-new-01j00000000000000000000000', title: '', body: '' });
const FOCUS_REQUEST_TOKEN = 41;

function requestBodyFocusFor(noteId: string) {
  useStore.setState({ editorFocusBodyRequest: { noteId, token: FOCUS_REQUEST_TOKEN } });
}

async function waitForLexicalEditor(): Promise<LexicalEditor> {
  await waitFor(() => expect(mocks.lexicalEditorHolder.editor?.getRootElement()).toBeTruthy());
  return mocks.lexicalEditorHolder.editor!;
}

function saveStatus() {
  return document.querySelector<HTMLElement>('.save-status')!;
}

// jsdom has no layout: Lexical scrolls a focused caret into view through Range geometry.
if (!('getBoundingClientRect' in Range.prototype)) {
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', { value: () => new DOMRect() });
}

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  mocks.lexicalEditorHolder.editor = null;
  mocks.getNote.mockResolvedValue(NEW_NOTE);
  mocks.updateNote.mockImplementation(async (note) => ({ ...note }));
  useStore.setState({
    editorFocusMode: false,
    desktopSidebarCollapsed: false,
    sidebarOpen: false,
    pluginsLoaded: true,
    editorFocusBodyRequest: null,
    readingTrail: EMPTY_READING_TRAIL,
    activeCategory: null,
  });
});

describe('Editor body focus for a newly created note', () => {
  it('puts the caret in the body, consumes the request, and typed text lands in the body', async () => {
    requestBodyFocusFor(NEW_NOTE.id);
    render(<Editor noteId={NEW_NOTE.id} initialMode="edit" />);
    const lexicalEditor = await waitForLexicalEditor();

    await waitFor(() => expect(document.activeElement).toBe(lexicalEditor.getRootElement()));
    expect(useStore.getState().editorFocusBodyRequest).toBeNull();

    // jsdom cannot type into a contenteditable; insert at the selection the focus left behind.
    await act(async () => {
      lexicalEditor.update(() => {
        const selection = $getSelection();
        if (!$isRangeSelection(selection)) throw new Error('focus left no caret in the body');
        selection.insertText('First words of a new note');
      });
    });
    pressModifierShortcut(lexicalEditor.getRootElement()!, 's');

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1), BEFORE_AUTOSAVE_WAIT_OPTIONS);
    expect(mocks.updateNote.mock.calls[0][0]).toMatchObject({ title: '', body: 'First words of a new note' });
  });

  it('ignores a request for another note', async () => {
    requestBodyFocusFor('some-other-note');
    render(<Editor noteId={NEW_NOTE.id} initialMode="edit" />);
    const lexicalEditor = await waitForLexicalEditor();

    expect(document.activeElement).not.toBe(lexicalEditor.getRootElement());
    expect(useStore.getState().editorFocusBodyRequest?.token).toBe(FOCUS_REQUEST_TOKEN);
  });

  it('does not steal focus from the title the user already clicked, but still consumes the request', async () => {
    requestBodyFocusFor(NEW_NOTE.id);
    // The composer waits for plugins; the user reaches the title first.
    useStore.setState({ pluginsLoaded: false });
    render(<Editor noteId={NEW_NOTE.id} initialMode="edit" />);
    const titleInput = await screen.findByRole('textbox', { name: 'Note title' });
    titleInput.focus();

    act(() => useStore.setState({ pluginsLoaded: true }));
    await waitForLexicalEditor();

    await waitFor(() => expect(useStore.getState().editorFocusBodyRequest).toBeNull());
    expect(document.activeElement).toBe(titleInput);
  });
});

describe('Editor body focus respects any focus the user already placed', () => {
  it('does not steal focus from a header button clicked while the body was loading', async () => {
    requestBodyFocusFor(NEW_NOTE.id);
    useStore.setState({ pluginsLoaded: false });
    render(<Editor noteId={NEW_NOTE.id} initialMode="edit" />);
    const findButton = await screen.findByRole('button', { name: 'Find in note' });
    findButton.focus();

    act(() => useStore.setState({ pluginsLoaded: true }));
    await waitForLexicalEditor();

    await waitFor(() => expect(useStore.getState().editorFocusBodyRequest).toBeNull());
    expect(document.activeElement).toBe(findButton);
  });
});

describe('Editor save status', () => {
  it('moves through Saved, Unsaved changes, Saving…, Not saved, and back to Saved on a retry', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    const source = await screen.findByDisplayValue('baseline body');
    expect(saveStatus().textContent).toBe('Saved');
    expect(saveStatus().getAttribute('role')).toBe('status');

    fireEvent.change(source, { target: { value: 'draft one' } });
    expect(saveStatus().textContent).toBe('Unsaved changes');

    const failingSave = deferred<NoteDto>();
    mocks.updateNote.mockImplementationOnce(() => failingSave.promise);
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(saveStatus().textContent).toBe('Saving…');

    await act(async () => failingSave.reject(new Error('disk full')));
    expect(saveStatus().textContent).toBe('Not saved');
    const errorBanner = screen.getByRole('alert');
    expect(errorBanner.textContent).toContain('disk full');
    expect(saveStatus().getAttribute('aria-describedby')).toBe(errorBanner.id);
    expect(saveStatus().title).toContain('disk full');

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(saveStatus().textContent).toBe('Saved'));
    expect(mocks.updateNote.mock.calls.at(-1)?.[0].body).toBe('draft one');
    expect(saveStatus().getAttribute('aria-describedby')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('drops Not saved once the banner shows a different problem, never leaving the two out of step', async () => {
    const tableNote = unlockedNote({ id: 'table-1', type: 'table', title: 'Table', body: '' });
    mocks.getNote.mockResolvedValue(tableNote);
    mocks.saveTableData.mockRejectedValueOnce(new Error('disk full'));
    render(<Editor noteId={tableNote.id} initialMode="source" />);
    const csvSource = await screen.findByRole('textbox', { name: 'Table CSV source' });
    fireEvent.change(csvSource, { target: { value: 'a,b\nc,d' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(saveStatus().textContent).toBe('Not saved'));

    // Malformed CSV keeps the user in source mode and replaces the banner with the parse error.
    fireEvent.change(csvSource, { target: { value: '"unclosed' } });
    fireEvent.click(screen.getByRole('tab', { name: 'Edit' }));

    const banner = await screen.findByRole('alert');
    expect(banner.textContent).not.toContain('disk full');
    expect(saveStatus().textContent).toBe('Unsaved changes');
    expect(saveStatus().getAttribute('aria-describedby')).toBeNull();
  });

  it('keeps showing Not saved while more text is typed after a failure', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    mocks.updateNote.mockRejectedValueOnce(new Error('disk full'));
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    const source = await screen.findByDisplayValue('baseline body');
    fireEvent.change(source, { target: { value: 'draft one' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(saveStatus().textContent).toBe('Not saved'));

    fireEvent.change(source, { target: { value: 'draft one and more' } });
    expect(saveStatus().textContent).toBe('Not saved');
  });
});

describe('Editor keyboard shortcuts', () => {
  it('saves with Cmd/Ctrl+S pressed in the title field', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="edit" />);
    await waitForLexicalEditor();
    const titleInput = await screen.findByRole('textbox', { name: 'Note title' });
    fireEvent.change(titleInput, { target: { value: 'Retitled' } });

    pressModifierShortcut(titleInput, 's');

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1), BEFORE_AUTOSAVE_WAIT_OPTIONS);
    expect(mocks.updateNote.mock.calls[0][0]).toMatchObject({ title: 'Retitled' });
  });

  it('saves with Cmd/Ctrl+S pressed in the Source textarea', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    const source = await screen.findByDisplayValue('baseline body');
    fireEvent.change(source, { target: { value: 'typed in source' } });

    pressModifierShortcut(source, 's');

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1), BEFORE_AUTOSAVE_WAIT_OPTIONS);
    expect(mocks.updateNote.mock.calls[0][0].body).toBe('typed in source');
  });

  it('saves with Cmd/Ctrl+S in Read mode when nothing has focus, and does nothing when clean', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    await screen.findByDisplayValue('baseline body');

    fireEvent.click(screen.getByRole('tab', { name: 'Read' }));
    (document.activeElement as HTMLElement | null)?.blur();
    expect(document.activeElement).toBe(document.body);
    pressModifierShortcut(document.body, 's');
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(mocks.updateNote).not.toHaveBeenCalled();
    expect(screen.queryByRole('alert')).toBeNull();

    fireEvent.click(screen.getByRole('tab', { name: 'Source' }));
    fireEvent.change(await screen.findByDisplayValue('baseline body'), { target: { value: 'edited, then read' } });
    fireEvent.click(screen.getByRole('tab', { name: 'Read' }));
    (document.activeElement as HTMLElement | null)?.blur();
    pressModifierShortcut(document.body, 's');

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1), BEFORE_AUTOSAVE_WAIT_OPTIONS);
    expect(mocks.updateNote.mock.calls[0][0].body).toBe('edited, then read');
  });

  it('leaves Cmd/Ctrl+S alone outside the editor', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    const source = await screen.findByDisplayValue('baseline body');
    fireEvent.change(source, { target: { value: 'edited' } });
    const outside = document.createElement('input');
    document.body.appendChild(outside);
    try {
      pressModifierShortcut(outside, 's');
      await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
      expect(mocks.updateNote).not.toHaveBeenCalled();
    } finally {
      outside.remove();
    }
  });

  it('opens find with Cmd/Ctrl+F and shows the Find toggle pressed', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    const findButton = await screen.findByRole('button', { name: 'Find in note' });
    expect(findButton.getAttribute('aria-pressed')).toBe('false');

    pressModifierShortcut(document.body, 'f');

    expect(await screen.findByRole('textbox', { name: 'Find in note' })).toBeTruthy();
    expect(findButton.getAttribute('aria-pressed')).toBe('true');
  });

  it('shows the shortcut keys in the Save and Find tooltips', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    const findButton = await screen.findByRole('button', { name: 'Find in note' });
    expect(findButton.title).toBe(`Find in note (${formatShortcutForTooltip(APP_SHORTCUTS.findInNote.id)})`);
    expect(screen.getByRole('button', { name: 'Save' }).title)
      .toBe(`Save (${formatShortcutForTooltip(APP_SHORTCUTS.saveNote.id)})`);
  });
});

describe('Editor Back button names its destination', () => {
  const trailFrom = (view: View): ReadingTrail => ({ entries: [{ kind: 'view', view }], scrollToRestore: null });
  const gardenCategory = { name: 'garden', long_name: 'Garden', heading_level: 1, hidden_in_lists: false };
  it.each([
    [{ readingTrail: EMPTY_READING_TRAIL, activeCategory: null }, 'Back to Notebox'],
    [{ readingTrail: trailFrom('unsorted'), activeCategory: null }, 'Back to Notebox'],
    [{ readingTrail: trailFrom('book'), activeCategory: null }, 'Back to Book View'],
    [{ readingTrail: trailFrom('search'), activeCategory: null }, 'Back to Search'],
    [{ readingTrail: trailFrom('category'), activeCategory: 'garden', categories: [gardenCategory] }, 'Back to Garden'],
    [{
      readingTrail: {
        entries: [
          { kind: 'view' as const, view: 'search' as const },
          { kind: 'note' as const, noteId: 'journal', mode: 'read' as const, title: 'Field journal', scrollOffsets: {} },
        ],
        scrollToRestore: null,
      },
      activeCategory: null,
    }, 'Back to “Field journal”'],
  ])('%o → %s', async (storeState, expectedLabel) => {
    useStore.setState(storeState);
    mocks.getNote.mockResolvedValue(unlockedNote());
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    const back = await screen.findByRole('button', { name: expectedLabel });
    expect(back.title).toBe(expectedLabel);
    // Wide layout: the destination is visible text, not only the accessible name.
    expect(back.textContent).toContain(expectedLabel);
  });

  it('skips a trail stop merged into the open note and goes back to the list', async () => {
    const openNote = unlockedNote();
    useStore.setState({
      view: 'editor',
      editingNoteId: openNote.id,
      readingTrail: {
        entries: [
          { kind: 'view', view: 'search' },
          { kind: 'note', noteId: 'merged-away-source', mode: 'read', title: 'Merged source', scrollOffsets: {} },
        ],
        scrollToRestore: null,
      },
    });
    mocks.resolveNoteLink.mockImplementation(async (noteId) => (noteId === 'merged-away-source' ? openNote.id : noteId));
    mocks.getNote.mockResolvedValue(openNote);
    render(<Editor noteId={openNote.id} initialMode="read" />);

    fireEvent.click(await screen.findByRole('button', { name: 'Back to “Merged source”' }));

    await waitFor(() => expect(useStore.getState().view).toBe('search'));
    expect(useStore.getState().editingNoteId).toBeNull();
  });

});
