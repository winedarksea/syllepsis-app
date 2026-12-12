import { beforeEach, describe, expect, it } from 'vitest';
import { useStore } from './store';

describe('editor return navigation', () => {
  beforeEach(() => {
    useStore.setState({
      view: 'unsorted',
      editingNoteId: null,
      editingMode: 'read',
      editorReturnView: null,
      graphMode: 'categories',
      activeWorld: null,
      desktopSidebarCollapsed: false,
    });
  });

  it('returns to graph after opening a note from graph', () => {
    useStore.getState().setView('graph');
    useStore.getState().openEditor('note-1');

    expect(useStore.getState().view).toBe('editor');
    expect(useStore.getState().editingMode).toBe('edit');
    expect(useStore.getState().editorReturnView).toBe('graph');

    useStore.getState().closeEditor();

    expect(useStore.getState().view).toBe('graph');
    expect(useStore.getState().editingNoteId).toBeNull();
    expect(useStore.getState().editorReturnView).toBeNull();
  });

  it('preserves the original return view when moving between notes in the editor', () => {
    useStore.getState().setView('graph');
    useStore.getState().openEditor('note-1');
    useStore.getState().openEditor('note-2');
    useStore.getState().closeEditor();

    expect(useStore.getState().view).toBe('graph');
  });

  it('returns to the same graph mode after opening a note from graph or timeline', () => {
    useStore.getState().setGraphMode('timeline');
    useStore.getState().setView('graph');
    useStore.getState().openEditor('note-1');

    useStore.getState().closeEditor();

    expect(useStore.getState().view).toBe('graph');
    expect(useStore.getState().graphMode).toBe('timeline');
  });

  it('returns to kanban mode after opening a note from graph', () => {
    useStore.getState().setGraphMode('kanban');
    useStore.getState().setView('graph');
    useStore.getState().openEditor('note-1');

    useStore.getState().closeEditor();

    expect(useStore.getState().view).toBe('graph');
    expect(useStore.getState().graphMode).toBe('kanban');
  });

  it('keeps timeline ranges off by default', () => {
    expect(useStore.getState().timelinePrimaryDate).toBe('created');
    expect(useStore.getState().timelineRangeEndDate).toBeNull();
  });

  it('returns to the same world map after opening a note from worlds', () => {
    useStore.getState().setActiveWorld('map-1');
    useStore.getState().setView('worlds');
    useStore.getState().openEditor('note-1');

    useStore.getState().closeEditor();

    expect(useStore.getState().view).toBe('worlds');
    expect(useStore.getState().activeWorld).toBe('map-1');
  });

  it('returns to unsorted when no return view was captured', () => {
    useStore.setState({ view: 'editor', editorReturnView: null, editingNoteId: 'note-1' });
    useStore.getState().closeEditor();

    expect(useStore.getState().view).toBe('unsorted');
  });

  it('keeps desktop sidebar collapse session-scoped and shown by default', () => {
    expect(useStore.getState().desktopSidebarCollapsed).toBe(false);

    useStore.getState().setDesktopSidebarCollapsed(true);
    expect(useStore.getState().desktopSidebarCollapsed).toBe(true);

    useStore.getState().setDesktopSidebarCollapsed(false);
    expect(useStore.getState().desktopSidebarCollapsed).toBe(false);
  });
});

describe('opening a book resets per-book state', () => {
  it('setBook while another book is open clears the previous book state', () => {
    useStore.getState().setBook({ name: 'A', path: '/books/a', book_id: 'book-1', open_warning: null });
    useStore.setState({
      view: 'worlds',
      activeWorld: 'world-a',
      activeCategory: 'garden',
      editingNoteId: 'note-a',
      commentaryFocusId: 'commentary-a',
      editorReturnView: 'graph',
      categories: [{ name: 'garden', long_name: 'Garden', heading_level: 1, hidden_in_lists: false }],
      unsortedCount: 4,
    });

    useStore.getState().setBook({ name: 'B', path: '/books/b', book_id: 'book-2', open_warning: null });

    const state = useStore.getState();
    expect(state.book?.path).toBe('/books/b');
    expect(state.view).toBe('unsorted');
    expect(state.activeWorld).toBeNull();
    expect(state.activeCategory).toBeNull();
    expect(state.editingNoteId).toBeNull();
    expect(state.commentaryFocusId).toBeNull();
    expect(state.editorReturnView).toBeNull();
    expect(state.categories).toEqual([]);
    expect(state.unsortedCount).toBe(0);
  });
});

describe('editor body-focus request', () => {
  beforeEach(() => {
    useStore.setState({ view: 'unsorted', editingNoteId: null, editorFocusBodyRequest: null });
  });

  it('openEditor without options raises no request and clears a stale one', () => {
    useStore.getState().openEditor('note-1', 'edit', { focusBody: true });
    useStore.getState().openEditor('note-2');
    expect(useStore.getState().editorFocusBodyRequest).toBeNull();
    expect(useStore.getState().editingMode).toBe('edit');
  });

  it('focusBody stores a request for that note with a fresh token each time', () => {
    useStore.getState().openEditor('note-1', 'edit', { focusBody: true });
    const first = useStore.getState().editorFocusBodyRequest;
    expect(first?.noteId).toBe('note-1');
    useStore.getState().setView('unsorted');
    useStore.getState().openEditor('note-1', 'edit', { focusBody: true });
    const second = useStore.getState().editorFocusBodyRequest;
    expect(second?.noteId).toBe('note-1');
    expect(second?.token).not.toBe(first?.token);
  });

  it('consuming clears only the request it names; closing the editor clears it', () => {
    useStore.getState().openEditor('note-1', 'edit', { focusBody: true });
    const first = useStore.getState().editorFocusBodyRequest!;
    useStore.getState().openEditor('note-2', 'edit', { focusBody: true });
    useStore.getState().consumeEditorFocusBodyRequest(first.token);
    expect(useStore.getState().editorFocusBodyRequest?.noteId).toBe('note-2');

    useStore.getState().consumeEditorFocusBodyRequest(useStore.getState().editorFocusBodyRequest!.token);
    expect(useStore.getState().editorFocusBodyRequest).toBeNull();

    useStore.getState().openEditor('note-3', 'edit', { focusBody: true });
    useStore.getState().closeEditor();
    expect(useStore.getState().editorFocusBodyRequest).toBeNull();
  });
});
