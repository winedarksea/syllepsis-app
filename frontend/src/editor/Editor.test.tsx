import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { $createParagraphNode, $createTextNode, $getRoot, $getSelection, $isRangeSelection, type LexicalEditor, type ParagraphNode } from 'lexical';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import type { NoteDto } from '../types';
import { installLocalStorageStub, lockedNote, unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<() => Promise<NoteDto>>(),
  createCommentary: vi.fn(async () => ({ id: 'commentary-1' })),
  updateNote: vi.fn(async (note: NoteDto) => note),
  // Filled in by the mocked HistoryPlugin below so tests can drive the real Lexical editor.
  lexicalEditorHolder: { editor: null as LexicalEditor | null },
}));

vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    listNotes: vi.fn(async () => []),
    noteNeighbors: vi.fn(async () => ({})),
    noteEmbeddingDetails: vi.fn(async () => null),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    noteEditingFinished: vi.fn(async () => {}),
    createCommentary: mocks.createCommentary,
    enqueueLlmJob: vi.fn(async () => ({})),
    renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => `<p>${markdown}</p>`),
    allCategories: vi.fn(async () => []),
    // Needed once the Lexical composer mounts (edit mode): AutocompletePlugin looks up locations.
    locationLookup: vi.fn(async () => []),
    updateNote: mocks.updateNote,
  },
}));

// HistoryPlugin is behavior-free for these tests, so it doubles as the seam that hands the live
// LexicalEditor to the test (there is no other public handle on the composer's editor).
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

vi.mock('./MetaPanel', () => ({
  MetaPanel: () => null,
}));

vi.mock('./LlmToolsMenu', () => ({
  LlmToolsMenu: () => null,
}));

vi.mock('./CommentaryPanel', () => ({
  CommentaryPanel: () => <div data-testid="commentary-panel" />,
}));

vi.mock('./DrawingEditor', () => ({
  DrawingEditor: () => null,
}));

vi.mock('../components/RelatedCarousel', () => ({
  RelatedCarousel: ({
    collapsed,
    onCollapsedChange,
  }: {
    collapsed?: boolean;
    onCollapsedChange?: (collapsed: boolean) => void;
  }) => (
    <button
      type="button"
      data-testid="related-carousel"
      aria-pressed={collapsed ?? false}
      onClick={() => onCollapsedChange?.(!(collapsed ?? false))}
    >
      {collapsed ? 'related collapsed' : 'related open'}
    </button>
  ),
}));

vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));

vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

describe('Editor locked-note drafts', () => {
  beforeEach(() => {
    cleanup();
    installLocalStorageStub();
    localStorage.clear();
    vi.clearAllMocks();
    useStore.setState({
      editorFocusMode: false,
      desktopSidebarCollapsed: false,
      sidebarOpen: false,
      pluginsLoaded: true,
    });
    mocks.getNote.mockResolvedValue(lockedNote());
  });

  it('restores a locked source draft after unmounting and reopening', async () => {
    const first = render(<Editor noteId={lockedNote().id} initialMode="source" />);
    const textarea = await screen.findByDisplayValue('baseline body');

    fireEvent.change(textarea, { target: { value: 'unsaved proposal draft' } });
    first.unmount();

    render(<Editor noteId={lockedNote().id} initialMode="source" />);

    expect(await screen.findByDisplayValue('unsaved proposal draft')).toBeTruthy();
    expect(screen.getByRole('button', { name: /submit proposal/i })).toBeTruthy();
  });

  it('submits the latest locked source draft and clears the stored draft', async () => {
    render(<Editor noteId={lockedNote().id} initialMode="source" />);
    const textarea = await screen.findByDisplayValue('baseline body');

    fireEvent.change(textarea, { target: { value: 'proposal body now' } });
    fireEvent.click(screen.getByRole('button', { name: /submit proposal/i }));

    await waitFor(() => {
      expect(mocks.createCommentary).toHaveBeenCalledWith(
        lockedNote().id,
        'proposal',
        'proposal body now',
      );
    });

    cleanup();
    render(<Editor noteId={lockedNote().id} initialMode="source" />);
    expect(await screen.findByDisplayValue('baseline body')).toBeTruthy();
  });
});

describe('Editor save flushes the pending body', () => {
  beforeEach(() => {
    cleanup();
    installLocalStorageStub();
    localStorage.clear();
    vi.clearAllMocks();
    mocks.lexicalEditorHolder.editor = null;
    useStore.setState({
      editorFocusMode: false,
      desktopSidebarCollapsed: false,
      sidebarOpen: false,
      pluginsLoaded: true,
    });
    mocks.getNote.mockResolvedValue(unlockedNote());
  });

  // Regression guard for the stale-body save race: the markdown conversion is debounced, so a save
  // that lands before the debounce fires must still persist the newest keystrokes.
  it('persists the just-typed markdown, not the pre-flush state', async () => {
    render(<Editor noteId={unlockedNote().id} initialMode="edit" />);
    await waitFor(() => expect(mocks.lexicalEditorHolder.editor).toBeTruthy());
    const lexicalEditor = mocks.lexicalEditorHolder.editor!;

    // Type into the real editor. Only microtasks are flushed (Lexical commits its update in one),
    // so the 250ms coalescing timer is still pending and `currentBody` state is one render behind.
    await act(async () => {
      lexicalEditor.update(() => {
        const root = $getRoot();
        root.clear();
        const paragraph = $createParagraphNode();
        paragraph.append($createTextNode('freshly typed line'));
        root.append(paragraph);
      });
    });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalled());
    const savedNote = mocks.updateNote.mock.calls[0][0];
    expect(savedNote.body).toBe('freshly typed line');
    expect(savedNote.baseline_body).toBe('baseline body');
  });

  it('carries the pending body into a mode switch out of edit mode', async () => {
    render(<Editor noteId={unlockedNote().id} initialMode="edit" />);
    await waitFor(() => expect(mocks.lexicalEditorHolder.editor).toBeTruthy());
    const lexicalEditor = mocks.lexicalEditorHolder.editor!;

    await act(async () => {
      lexicalEditor.update(() => {
        const root = $getRoot();
        root.clear();
        const paragraph = $createParagraphNode();
        paragraph.append($createTextNode('markdown for source mode'));
        root.append(paragraph);
      });
    });
    fireEvent.click(screen.getByRole('tab', { name: /^source$/i }));

    expect(await screen.findByDisplayValue('markdown for source mode')).toBeTruthy();
  });

  /** Edit mode with the baseline body imported; returns the live Lexical editor. */
  async function renderEditModeAtBaseline(): Promise<LexicalEditor> {
    render(<Editor noteId={unlockedNote().id} initialMode="edit" />);
    await waitFor(() => expect(mocks.lexicalEditorHolder.editor).toBeTruthy());
    const lexicalEditor = mocks.lexicalEditorHolder.editor!;
    await waitFor(() => expect(lexicalEditor.getEditorState().read(() => $getRoot().getTextContent())).toBe('baseline body'));
    return lexicalEditor;
  }

  /** Cmd+S, then one macrotask: far short of the 1.5s autosave, so any save seen is explicit. */
  async function pressSaveShortcut(lexicalEditor: LexicalEditor) {
    const rootElement = lexicalEditor.getRootElement();
    expect(rootElement).toBeTruthy();
    fireEvent.keyDown(rootElement!, { key: 's', metaKey: true });
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
  }

  // Decision 1 of the 2026-12-06 plan: opening and saving a note without edits writes nothing.
  it('makes no updateNote call for an explicit save without edits', async () => {
    const lexicalEditor = await renderEditModeAtBaseline();

    // Placing the cursor is a selection-only update, not an edit.
    await act(async () => {
      lexicalEditor.update(() => { $getRoot().selectEnd(); });
    });
    await pressSaveShortcut(lexicalEditor);

    expect(mocks.updateNote).not.toHaveBeenCalled();
    expect(screen.queryByTitle('Unsaved changes')).toBeNull();
  });

  // Positive control for the test above: the same harness does save once the body is edited.
  it('saves on an explicit save after a body edit', async () => {
    const lexicalEditor = await renderEditModeAtBaseline();

    await act(async () => {
      lexicalEditor.update(() => {
        $getRoot().getFirstChildOrThrow<ParagraphNode>().append($createTextNode(' edited'));
      });
    });
    await pressSaveShortcut(lexicalEditor);

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[0][0].body).toBe('baseline body edited');
  });

  it('keeps the same draft and selection across editor width changes', async () => {
    let onEditorResize: ResizeObserverCallback | undefined;
    class TestResizeObserver {
      constructor(callback: ResizeObserverCallback) {
        onEditorResize = callback;
      }
      observe() {}
      disconnect() {}
    }
    vi.stubGlobal('ResizeObserver', TestResizeObserver);
    try {
      const lexicalEditor = await renderEditModeAtBaseline();
      const editorElement = lexicalEditor.getRootElement();
      await act(async () => {
        lexicalEditor.update(() => {
          const newText = $createTextNode(' unsaved draft');
          $getRoot().getFirstChildOrThrow<ParagraphNode>().append(newText);
          newText.select(1, 8);
        });
      });
      const resizeEditor = (width: number) => act(() => {
        onEditorResize?.([{ contentRect: { width } } as ResizeObserverEntry], {} as ResizeObserver);
      });
      resizeEditor(384);
      expect(screen.getByRole('button', { name: 'Format' })).toBeTruthy();
      resizeEditor(900);
      expect(screen.queryByRole('button', { name: 'Format' })).toBeNull();

      expect(screen.getByRole('textbox', { name: 'Note body' })).toBe(editorElement);
      expect(mocks.lexicalEditorHolder.editor).toBe(lexicalEditor);
      expect(lexicalEditor.getEditorState().read(() => {
        const selection = $getSelection();
        return $isRangeSelection(selection) ? selection.getTextContent() : null;
      })).toBe('unsaved');
      fireEvent.click(screen.getByRole('button', { name: 'Save' }));
      await waitFor(() => expect(mocks.updateNote.mock.calls[0]?.[0].body).toBe('baseline body unsaved draft'));
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('saves on an explicit save after a title-only edit', async () => {
    const lexicalEditor = await renderEditModeAtBaseline();

    fireEvent.change(screen.getByPlaceholderText('Note title…'), { target: { value: 'Retitled' } });
    await pressSaveShortcut(lexicalEditor);

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[0][0]).toMatchObject({ title: 'Retitled', body: 'baseline body' });
  });

  it('saves on an explicit save after a summary-only edit', async () => {
    const lexicalEditor = await renderEditModeAtBaseline();

    fireEvent.change(screen.getByPlaceholderText('One-line summary (optional)…'), { target: { value: 'New summary' } });
    await pressSaveShortcut(lexicalEditor);

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[0][0]).toMatchObject({ summary: 'New summary', body: 'baseline body' });
  });
});

describe('Editor focus mode layout controls', () => {
  beforeEach(() => {
    cleanup();
    installLocalStorageStub();
    localStorage.clear();
    vi.clearAllMocks();
    useStore.setState({
      editorFocusMode: false,
      desktopSidebarCollapsed: false,
      sidebarOpen: true,
      pluginsLoaded: true,
    });
    mocks.getNote.mockResolvedValue(unlockedNote());
  });

  it('collapses related notes and both sidebar modes when entering focus mode', async () => {
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    expect((await screen.findByTestId('related-carousel')).textContent).toBe('related open');

    fireEvent.click(screen.getByTitle('Focus mode'));

    expect(useStore.getState().editorFocusMode).toBe(true);
    expect(useStore.getState().desktopSidebarCollapsed).toBe(true);
    expect(useStore.getState().sidebarOpen).toBe(false);
    expect(screen.getByTestId('related-carousel').textContent).toBe('related collapsed');
  });

  it('expands the desktop sidebar on exit without reopening mobile sidebar or changing related notes', async () => {
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    const relatedCarousel = await screen.findByTestId('related-carousel');
    fireEvent.click(relatedCarousel);
    expect(screen.getByTestId('related-carousel').textContent).toBe('related collapsed');

    fireEvent.click(screen.getByTitle('Focus mode'));
    expect(screen.getByTestId('related-carousel').textContent).toBe('related collapsed');

    fireEvent.click(screen.getByTitle('Exit focus mode'));

    expect(useStore.getState().editorFocusMode).toBe(false);
    expect(useStore.getState().desktopSidebarCollapsed).toBe(false);
    expect(useStore.getState().sidebarOpen).toBe(false);
    expect(screen.getByTestId('related-carousel').textContent).toBe('related collapsed');
  });

  it('replaces the compact More button with Exit focus mode', async () => {
    vi.stubGlobal('innerWidth', 384);
    try {
      render(<Editor noteId={unlockedNote().id} initialMode="read" />);
      fireEvent.click(await screen.findByRole('button', { name: 'More editor actions' }));
      fireEvent.click(screen.getByRole('menuitem', { name: 'Focus' }));

      expect(screen.queryByRole('button', { name: 'More editor actions' })).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Exit focus mode' }));
      expect(screen.getByRole('button', { name: 'More editor actions' })).toBeTruthy();
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
