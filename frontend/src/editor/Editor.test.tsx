import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { $createParagraphNode, $createTextNode, $getRoot, $getSelection, $isRangeSelection, type LexicalEditor, type ParagraphNode } from 'lexical';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import type { NoteDto } from '../types';
import { BEFORE_AUTOSAVE_WAIT_OPTIONS, deferred, installLocalStorageStub, lockedNote, openTuckedSummaryField,
  pressModifierShortcut, unlockedNote, unsavedChangesIndicator } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<() => Promise<NoteDto>>(),
  createCommentary: vi.fn(async () => ({ id: 'commentary-1' })),
  updateNote: vi.fn(async (note: NoteDto) => note),
  // Filled in by the mocked HistoryPlugin below so tests can drive the real Lexical editor.
  lexicalEditorHolder: { editor: null as LexicalEditor | null },
}));

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));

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
  MarkdownRenderer: ({ markdown, className }: { markdown: string; className?: string }) => (
    <div data-testid="rendered-markdown" className={className}>{markdown}</div>
  ),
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

  /** Cmd/Ctrl+S in the body, then one macrotask: far short of autosave, so any save seen is explicit. */
  async function pressSaveShortcut(lexicalEditor: LexicalEditor) {
    const rootElement = lexicalEditor.getRootElement();
    expect(rootElement).toBeTruthy();
    pressModifierShortcut(rootElement!, 's');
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
    expect(unsavedChangesIndicator()).toBeNull();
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

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1), BEFORE_AUTOSAVE_WAIT_OPTIONS);
    expect(mocks.updateNote.mock.calls[0][0].body).toBe('baseline body edited');
  });

  it('keeps the same draft and selection across editor width changes', async () => {
    // Other fields (the wrapping title) observe their own size too, so every callback is kept.
    const resizeCallbacks: ResizeObserverCallback[] = [];
    class TestResizeObserver {
      constructor(callback: ResizeObserverCallback) {
        resizeCallbacks.push(callback);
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
        for (const callback of resizeCallbacks) {
          callback([{ contentRect: { width } } as ResizeObserverEntry], {} as ResizeObserver);
        }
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

  it('typesets the edit surface and the read body with the shared prose stylesheet', async () => {
    const lexicalEditor = await renderEditModeAtBaseline();
    expect(lexicalEditor.getRootElement()?.classList.contains('prose')).toBe(true);

    cleanup();
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    const readBody = await screen.findByTestId('rendered-markdown');
    expect(readBody.classList.contains('editor-read-body')).toBe(true);
    expect(readBody.classList.contains('prose')).toBe(true);
  });

  it('saves on an explicit save after a title-only edit', async () => {
    const lexicalEditor = await renderEditModeAtBaseline();

    fireEvent.change(screen.getByPlaceholderText('Note title…'), { target: { value: 'Retitled' } });
    await pressSaveShortcut(lexicalEditor);

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1), BEFORE_AUTOSAVE_WAIT_OPTIONS);
    expect(mocks.updateNote.mock.calls[0][0]).toMatchObject({ title: 'Retitled', body: 'baseline body' });
  });

  it('saves on an explicit save after a summary-only edit', async () => {
    const lexicalEditor = await renderEditModeAtBaseline();

    fireEvent.change(openTuckedSummaryField(), { target: { value: 'New summary' } });
    await pressSaveShortcut(lexicalEditor);

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1), BEFORE_AUTOSAVE_WAIT_OPTIONS);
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

    const relatedCarousel = await screen.findByTestId('related-carousel');
    expect(relatedCarousel.textContent).toBe('related collapsed');
    fireEvent.click(relatedCarousel);
    expect(screen.getByTestId('related-carousel').textContent).toBe('related open');

    fireEvent.click(screen.getByTitle('Focus mode'));

    expect(useStore.getState().editorFocusMode).toBe(true);
    expect(useStore.getState().desktopSidebarCollapsed).toBe(true);
    expect(useStore.getState().sidebarOpen).toBe(false);
    expect(screen.getByTestId('related-carousel').textContent).toBe('related collapsed');
  });

  it('expands the desktop sidebar on exit without reopening mobile sidebar or changing related notes', async () => {
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    expect((await screen.findByTestId('related-carousel')).textContent).toBe('related collapsed');

    fireEvent.click(screen.getByTitle('Focus mode'));
    expect(screen.getByTestId('related-carousel').textContent).toBe('related collapsed');

    fireEvent.click(screen.getByTitle('Exit focus mode'));

    expect(useStore.getState().editorFocusMode).toBe(false);
    expect(useStore.getState().desktopSidebarCollapsed).toBe(false);
    expect(useStore.getState().sidebarOpen).toBe(false);
    expect(screen.getByTestId('related-carousel').textContent).toBe('related collapsed');
  });

  it('collapses the desktop sidebar when the editor opens in a persisted focus mode', async () => {
    useStore.setState({ editorFocusMode: true, sidebarOpen: false });
    const { unmount } = render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    await screen.findByTitle('Exit focus mode');
    expect(useStore.getState().desktopSidebarCollapsed).toBe(true);

    // Leaving the editor gives the sidebar back to every other view, as the user had it.
    unmount();
    expect(useStore.getState().desktopSidebarCollapsed).toBe(false);
    expect(useStore.getState().editorFocusMode).toBe(true);
  });

  it('restores a sidebar the user had collapsed before Focus', async () => {
    useStore.setState({ editorFocusMode: true, sidebarOpen: false, desktopSidebarCollapsed: true });
    const { unmount } = render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    await screen.findByTitle('Exit focus mode');
    unmount();
    expect(useStore.getState().desktopSidebarCollapsed).toBe(true);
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

describe('Compact note chrome', () => {
  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    vi.stubGlobal('innerWidth', 384);
    useStore.setState({ editorFocusMode: false, pluginsLoaded: true });
    mocks.getNote.mockResolvedValue(unlockedNote({ title: 'A long title to read in Details', summary: 'A note summary' }));
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('edits the title in the header in no mode: Read shows it there, editing moves it over the body', async () => {
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    const header = within(await screen.findByRole('banner'));
    const readTitle = header.getByRole<HTMLInputElement>('textbox', { name: 'Note title' });
    expect(readTitle.readOnly).toBe(true);
    expect(screen.queryByRole('group', { name: 'Formatting' })).toBeNull();
    fireEvent.click(header.getByRole('button', { name: 'Note mode: Read' }));
    fireEvent.click(header.getByRole('menuitemradio', { name: 'Source' }));

    // One title on screen: the editable one, full width and wrapping, above the body. The header
    // names where Back goes instead.
    expect(header.queryByRole('textbox', { name: 'Note title' })).toBeNull();
    expect(header.queryByText('A long title to read in Details')).toBeNull();
    expect(header.getByRole('button', { name: 'Back to Notebox' }).textContent).toContain('Notebox');
    const title = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Note title' });
    expect(title.tagName).toBe('TEXTAREA');
    expect(title.readOnly).toBe(false);
    expect(title.closest('.editor-meta')?.hasAttribute('hidden')).toBe(false);
    expect(screen.queryByRole('region', { name: 'Note details' })).toBeNull();
    expect(screen.queryByRole('group', { name: 'Formatting' })).toBeNull();
    // A line break would split the stored title, so typed or pasted ones become spaces.
    fireEvent.change(title, { target: { value: 'Title edited\nfrom Source' } });
    expect(title.value).toBe('Title edited from Source');
    fireEvent.click(header.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote.mock.calls[0]?.[0].title).toBe('Title edited from Source'));

    fireEvent.click(header.getByRole('button', { name: 'Note mode: Source' }));
    fireEvent.click(header.getByRole('menuitemradio', { name: 'Edit' }));
    const formatting = await screen.findByRole('group', { name: 'Formatting' });
    expect(formatting.parentElement?.classList.contains('editor-compact-tools')).toBe(true);
    expect(formatting.closest('.editor-header-action-row')).toBeTruthy();
    // Formatting comes first on the row; Details closes it.
    expect(formatting.parentElement?.previousElementSibling).toBeNull();
    expect(header.getByRole('button', { name: 'Details' })).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Note title' })).toBe(title);
  });

  it('opens the full title, properties and summary from the action row\'s Details', async () => {
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    const more = await screen.findByRole('button', { name: 'More editor actions' });
    fireEvent.click(more);
    expect(screen.queryByRole('menuitem', { name: 'Details' })).toBeNull();
    fireEvent.click(more);
    expect(screen.queryByRole('region', { name: 'Note details' })).toBeNull();
    // Read mode has no formatting tools; Details stays on the action row.
    expect(screen.queryByRole('group', { name: 'Formatting' })).toBeNull();
    expect(screen.queryByRole('group', { name: 'Note properties' })).toBeNull();
    const toggle = screen.getByRole('button', { name: 'Details', expanded: false });
    fireEvent.click(toggle);
    const details = screen.getByRole('region', { name: 'Note details' });
    expect(within(details).getByText('A long title to read in Details')).toBeTruthy();
    expect(within(details).getByRole('group', { name: 'Note properties' })).toBeTruthy();
    expect(within(details).getByDisplayValue('A note summary')).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(details));
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    fireEvent.click(toggle);
    expect(screen.queryByRole('region', { name: 'Note details' })).toBeNull();
  });
});

describe('Android system Back in a note', () => {
  const unregister = vi.fn(async () => {});
  const previousCloseEditor = useStore.getState().closeEditor;
  const closeEditor = vi.fn();

  beforeEach(() => {
    cleanup();
    vi.clearAllMocks();
    vi.stubGlobal('innerWidth', 384);
    vi.stubGlobal('isTauri', true);
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Android');
    vi.mocked(onBackButtonPress).mockResolvedValue({ plugin: 'app', event: 'back-button', channelId: 1, unregister });
    useStore.setState({ closeEditor, pluginsLoaded: true, editorFocusMode: false });
    mocks.getNote.mockResolvedValue(unlockedNote());
  });

  afterEach(() => {
    cleanup();
    useStore.setState({ closeEditor: previousCloseEditor });
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  function pressSystemBack() {
    act(() => vi.mocked(onBackButtonPress).mock.calls[0][0]({ canGoBack: false }));
  }

  it('dismisses note menus and Details before leaving and unregisters on unmount', async () => {
    const view = render(<Editor noteId={unlockedNote().id} initialMode="edit" />);
    const format = await screen.findByRole('button', { name: 'Format' });
    fireEvent.click(format);
    pressSystemBack();
    expect(screen.queryByRole('group', { name: 'Format options' })).toBeNull();
    const more = screen.getByRole('button', { name: 'More editor actions' });
    fireEvent.click(more);
    pressSystemBack();
    expect(screen.queryByRole('menu', { name: 'Editor actions' })).toBeNull();
    const detailsToggle = screen.getByRole('button', { name: 'Details' });
    fireEvent.click(detailsToggle);
    pressSystemBack();
    expect(screen.queryByRole('region', { name: 'Note details' })).toBeNull();
    // Back closes Details first and returns focus to the toggle that opened it.
    expect(document.activeElement).toBe(detailsToggle);
    expect(closeEditor).not.toHaveBeenCalled();
    pressSystemBack();
    await waitFor(() => expect(closeEditor).toHaveBeenCalledTimes(1));
    view.unmount();
    expect(unregister).toHaveBeenCalledTimes(1);
  });

  it('shares the arrow’s pending save and keeps the draft on failure', async () => {
    const pending = deferred<NoteDto>();
    mocks.updateNote.mockImplementationOnce(() => pending.promise);
    render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    const source = await screen.findByRole<HTMLTextAreaElement>('textbox', { name: 'Note source' });
    fireEvent.change(source, { target: { value: 'Unsaved Android draft' } });
    pressSystemBack();
    fireEvent.click(screen.getByRole('button', { name: /^Back to / }));
    pressSystemBack();
    expect(mocks.updateNote).toHaveBeenCalledTimes(1);
    expect(closeEditor).not.toHaveBeenCalled();

    pending.reject(new Error('disk full'));
    expect(await screen.findByText(/disk full/)).toBeTruthy();
    expect(source.value).toBe('Unsaved Android draft');
    expect(closeEditor).not.toHaveBeenCalled();
    pressSystemBack();
    await waitFor(() => expect(closeEditor).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[1]?.[0].body).toBe('Unsaved Android draft');
  });
});
