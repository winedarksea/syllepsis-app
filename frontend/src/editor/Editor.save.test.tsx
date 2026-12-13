// Save-path regression tests: in-flight save queuing, dirty tracking, actions that must not run
// after a failed save, note-switch flushes, and table/drawing save edge cases.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { createRef, type MutableRefObject } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor, type EditorBookSwitchHandle } from './Editor';
import { useStore } from '../lib/store';
import type { BookInfo, NoteDto, NoteNeighbors, TableData } from '../types';
import { useBookOrderStore } from '../lib/bookOrderStore';
import { StaleTableDataError } from '../lib/tableDataSaveErrors';
import { deferred, installLocalStorageStub, unlockedNote, unsavedChangesIndicator } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  saveTableData: vi.fn<(id: string, rows: string[][], expectedCsvRevision: string) => Promise<string>>(),
  readTableData: vi.fn<(id: string) => Promise<TableData>>(),
  listNotes: vi.fn<() => Promise<NoteDto[]>>(),
  noteNeighbors: vi.fn<(id: string) => Promise<NoteNeighbors>>(),
  prepareMerge: vi.fn(),
  splitNote: vi.fn<() => Promise<{ first: NoteDto; placement_warnings?: string[] }>>(),
  extractNoteRange: vi.fn(),
  noteEditingFinished: vi.fn(async () => {}),
  drawingGetSvg: vi.fn<() => Promise<string | null>>(),
  metaPanelOnChange: { current: null as ((next: NoteDto) => void) | null },
}));

vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    saveTableData: mocks.saveTableData,
    readTableData: mocks.readTableData,
    saveDrawingSvg: vi.fn(async () => ({})),
    listNotes: mocks.listNotes,
    noteNeighbors: mocks.noteNeighbors,
    prepareMerge: mocks.prepareMerge,
    overlapCandidates: vi.fn(async () => []),
    relatedNotes: vi.fn(async () => []),
    splitNote: mocks.splitNote,
    noteHeadingSplitPoints: vi.fn(async () => []),
    extractNoteRange: mocks.extractNoteRange,
    noteEditingFinished: mocks.noteEditingFinished,
    noteEmbeddingDetails: vi.fn(async () => null),
    listCommentary: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
    assetData: vi.fn(async () => null),
  },
}));

vi.mock('../components/Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));
vi.mock('./MetaPanel', () => ({
  MetaPanel: ({ onChange }: { onChange: (next: NoteDto) => void }) => {
    mocks.metaPanelOnChange.current = onChange;
    return null;
  },
}));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));
// Stand-in canvas: exposes the test-controlled export function the way the real one does.
vi.mock('./DrawingEditor', () => ({
  DrawingEditor: ({ getSvgRef }: { getSvgRef: MutableRefObject<(() => Promise<string | null>) | null> }) => {
    getSvgRef.current = mocks.drawingGetSvg;
    return null;
  },
}));

const TABLE_NOTE_A = unlockedNote({ id: 'table-a', type: 'table', title: 'Table A', body: '' });
const TABLE_NOTE_B = unlockedNote({ id: 'table-b', type: 'table', title: 'Table B', body: '' });
const LOCKED_TABLE_NOTE = unlockedNote({
  id: 'table-locked', type: 'table', title: 'Locked table', body: '',
  metadata: { ...unlockedNote().metadata, lifecycle: { lock: 'unlock_delay' } },
});
const DRAWING_NOTE = unlockedNote({ id: 'drawing-1', type: 'drawing', title: 'Sketch', body: '' });
const MERGE_SOURCE = unlockedNote({ id: 'merge-source', title: 'Merge source' });
const NOTES_BY_ID = new Map(
  [unlockedNote(), TABLE_NOTE_A, TABLE_NOTE_B, LOCKED_TABLE_NOTE, DRAWING_NOTE, MERGE_SOURCE]
    .map((n) => [n.id, n]),
);
const TABLE_ROWS_BY_ID: Record<string, string[][]> = {
  'table-a': [['a1', 'a2']],
  'table-b': [['b1', 'b2']],
  'table-locked': [['disk1', 'disk2']],
};

const closeEditor = vi.fn();
const openEditor = vi.fn();

async function renderSourceNote(bookSwitchRef?: React.Ref<EditorBookSwitchHandle>) {
  render(<Editor noteId={unlockedNote().id} initialMode="source" bookSwitchRef={bookSwitchRef} />);
  return (await screen.findByDisplayValue('baseline body')) as HTMLTextAreaElement;
}

function editorMenuAction(name: string) {
  fireEvent.click(screen.getByRole('button', { name: 'More editor actions' }));
  return within(screen.getByRole('menu', { name: 'Editor actions' })).getByRole('menuitem', { name });
}

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  mocks.getNote.mockImplementation(async (id) => NOTES_BY_ID.get(id)!);
  mocks.updateNote.mockImplementation(async (note) => ({ ...note }));
  mocks.saveTableData.mockResolvedValue('revision-after-save');
  mocks.readTableData.mockImplementation(async (id) => ({
    rows: TABLE_ROWS_BY_ID[id].map((row) => [...row]),
    csv_revision: `${id}-revision-loaded`,
  }));
  mocks.listNotes.mockResolvedValue([]);
  mocks.noteNeighbors.mockResolvedValue({ previous: null, next: null });
  mocks.prepareMerge.mockReturnValue(new Promise(() => {}));
  mocks.splitNote.mockResolvedValue({ first: unlockedNote() });
  useStore.setState({
    editorFocusMode: false,
    desktopSidebarCollapsed: false,
    sidebarOpen: false,
    pluginsLoaded: true,
    closeEditor,
    openEditor,
  });
});

describe('Editor save queue', () => {
  it('queues a trailing save for edits typed while a save is in flight, and Back waits for it', async () => {
    const textarea = await renderSourceNote();
    const firstSave = deferred<NoteDto>();
    const secondSave = deferred<NoteDto>();
    mocks.updateNote.mockImplementationOnce(() => firstSave.promise).mockImplementationOnce(() => secondSave.promise);

    fireEvent.change(textarea, { target: { value: 'first edit' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));

    fireEvent.change(textarea, { target: { value: 'second edit' } });
    fireEvent.click(screen.getByRole('button', { name: /^Back to / }));
    // Back must not close while the newest text is still unsaved.
    expect(closeEditor).not.toHaveBeenCalled();

    firstSave.resolve({ ...unlockedNote(), body: 'first edit' });

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(2));
    const trailingSave = mocks.updateNote.mock.calls[1][0];
    expect(trailingSave.body).toBe('second edit');
    // The trailing save must build on the note the first save returned, not the stale closure.
    expect(trailingSave.baseline_body).toBe('first edit');
    fireEvent.change(textarea, { target: { value: 'newest edit' } });
    fireEvent.click(screen.getByRole('button', { name: /^Back to / }));
    expect(closeEditor).not.toHaveBeenCalled();
    secondSave.resolve(unlockedNote({ body: 'second edit' }));

    await waitFor(() => expect(closeEditor).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls.map(([note]) => note.body)).toEqual(['first edit', 'second edit', 'newest edit']);
  });

  it('keeps the note dirty when it was edited while the save was running', async () => {
    const textarea = await renderSourceNote();
    const firstSave = deferred<NoteDto>();
    mocks.updateNote.mockImplementationOnce(() => firstSave.promise);

    fireEvent.change(textarea, { target: { value: 'first edit' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    fireEvent.change(textarea, { target: { value: 'typed during save' } });
    firstSave.resolve({ ...unlockedNote(), body: 'first edit' });

    await screen.findByRole('button', { name: 'Save' });
    expect(unsavedChangesIndicator()).toBeTruthy();
  });

  it('clears dirty once a save completes with no newer edits', async () => {
    const textarea = await renderSourceNote();
    fireEvent.change(textarea, { target: { value: 'only edit' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(unsavedChangesIndicator()).toBeNull());
  });

  it('refuses a book switch until a newer draft typed during the save reaches disk', async () => {
    const bookSwitch = createRef<EditorBookSwitchHandle>();
    const textarea = await renderSourceNote(bookSwitch);
    const firstSave = deferred<NoteDto>();
    mocks.updateNote.mockImplementationOnce(() => firstSave.promise);

    fireEvent.change(textarea, { target: { value: 'first edit' } });
    let switching!: Promise<boolean>;
    act(() => { switching = bookSwitch.current!.saveBeforeSwitch(); });
    fireEvent.change(textarea, { target: { value: 'newer draft' } });
    await act(async () => {
      firstSave.resolve(unlockedNote({ body: 'first edit' }));
      await expect(switching).resolves.toBe(false);
    });

    expect(textarea.value).toBe('newer draft');
    expect(await screen.findByText(/new changes are still waiting to save/i)).toBeTruthy();
    await act(async () => { await expect(bookSwitch.current!.saveBeforeSwitch()).resolves.toBe(true); });
    expect(mocks.updateNote.mock.calls.at(-1)?.[0].body).toBe('newer draft');
  });
});

describe('Editor actions abort after a failed save', () => {
  beforeEach(() => vi.stubGlobal('innerWidth', 384));
  afterEach(() => vi.unstubAllGlobals());

  it('keeps an unsaved draft available when Save fails in the compact header', async () => {
    const textarea = await renderSourceNote();
    mocks.updateNote.mockRejectedValueOnce(new Error('disk full'));
    fireEvent.change(textarea, { target: { value: 'unsaved draft' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByText(/disk full/)).toBeTruthy();
    expect(textarea.value).toBe('unsaved draft');
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.updateNote.mock.calls[1]?.[0].body).toBe('unsaved draft'));
  });

  it('Back stays on the note when the save fails', async () => {
    const textarea = await renderSourceNote();
    mocks.updateNote.mockRejectedValueOnce(new Error('disk full'));
    fireEvent.change(textarea, { target: { value: 'unsaved words' } });
    fireEvent.click(screen.getByRole('button', { name: /^Back to / }));

    expect(await screen.findByText(/disk full/)).toBeTruthy();
    expect(closeEditor).not.toHaveBeenCalled();
    expect(mocks.noteEditingFinished).not.toHaveBeenCalled();
  });

  it('Merge does not run when the save fails', async () => {
    mocks.listNotes.mockResolvedValue([MERGE_SOURCE]);
    const textarea = await renderSourceNote();
    mocks.updateNote.mockRejectedValueOnce(new Error('disk full'));
    fireEvent.change(textarea, { target: { value: 'unsaved words' } });

    fireEvent.click(editorMenuAction('Merge'));
    fireEvent.click(await screen.findByRole('checkbox'));
    fireEvent.click(screen.getByRole('button', { name: /Preview merge of 1/ }));

    expect(await screen.findByText(/disk full/)).toBeTruthy();
    expect(mocks.prepareMerge).not.toHaveBeenCalled();
  });

  it('Split does not run when the save fails', async () => {
    const textarea = await renderSourceNote();
    mocks.updateNote.mockRejectedValueOnce(new Error('disk full'));
    fireEvent.change(textarea, { target: { value: 'alpha beta' } });
    textarea.setSelectionRange(5, 5);

    fireEvent.click(editorMenuAction('Split'));
    fireEvent.click(await screen.findByRole('radio', { name: 'Split at cursor' }));
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    expect(await screen.findByText(/disk full/)).toBeTruthy();
    expect(mocks.splitNote).not.toHaveBeenCalled();
  });

  it('reloads the note from disk when a split fails, so a retry or autosave never uses the pre-split text', async () => {
    const textarea = await renderSourceNote();
    mocks.splitNote.mockRejectedValueOnce(new Error('split exploded'));
    mocks.getNote.mockResolvedValue(unlockedNote({ body: 'baseline' }));

    textarea.setSelectionRange('baseline'.length, 'baseline'.length);
    fireEvent.click(editorMenuAction('Split'));
    expect((await screen.findByRole('radio', { name: 'Split at cursor' }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    expect(await screen.findByText(/split exploded/)).toBeTruthy();
    expect(await screen.findByDisplayValue('baseline')).toBeTruthy();
  });

  it('closes the split dialog and shows placement warnings from a split that happened', async () => {
    const textarea = await renderSourceNote();
    mocks.splitNote.mockResolvedValueOnce({
      first: unlockedNote({ body: 'baseline' }),
      placement_warnings: ['1 note file(s) could not be read; any that followed the original were not moved'],
    });

    textarea.setSelectionRange('baseline'.length, 'baseline'.length);
    fireEvent.click(editorMenuAction('Split'));
    expect((await screen.findByRole('radio', { name: 'Split at cursor' }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Split note' }));

    expect(await screen.findByText(/could not be read/)).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Split note' })).toBeNull());
  });

  it('extracts a Source selection after saving, and shows the original with its link', async () => {
    const textarea = await renderSourceNote();
    fireEvent.change(textarea, { target: { value: 'keep this. move this part.' } });
    textarea.setSelectionRange('keep this. '.length, 'keep this. move this part.'.length);
    const linkedBody = 'keep this. [move this part.](syllepsis://note/new-1)';
    mocks.extractNoteRange.mockResolvedValueOnce({
      source: unlockedNote({ body: linkedBody }),
      extracted: unlockedNote({ id: 'new-1', title: 'move this part.', body: 'move this part.' }),
      placement_warnings: [],
    });

    fireEvent.click(editorMenuAction('Extract selection'));
    fireEvent.click(screen.getByRole('button', { name: 'Extract' }));

    await waitFor(() => expect(mocks.extractNoteRange).toHaveBeenCalledWith({
      note_id: unlockedNote().id,
      range_start: 'keep this. '.length,
      range_end: 'keep this. move this part.'.length,
      expected_text: 'move this part.',
      new_title: 'move this part.',
    }));
    // The typed text was saved before core cut it.
    expect(mocks.updateNote.mock.calls.at(-1)?.[0].body).toBe('keep this. move this part.');
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Extract to linked note' })).toBeNull());
  });

  it('Next does not switch notes when the save fails', async () => {
    // Prev/Next read the cached book order: this note, then the merge source.
    useStore.setState({ book: { path: '/books/open' } as BookInfo });
    useBookOrderStore.setState({
      bookPath: '/books/open',
      order: [
        { id: unlockedNote().id, title: unlockedNote().title, summary: '' },
        { id: MERGE_SOURCE.id, title: MERGE_SOURCE.title, summary: '' },
      ],
      orderStructureRevision: 0,
      structureRevision: 0,
    });
    const textarea = await renderSourceNote();
    mocks.updateNote.mockRejectedValueOnce(new Error('disk full'));
    fireEvent.change(textarea, { target: { value: 'unsaved words' } });

    const nextButton = editorMenuAction('Next');
    await waitFor(() => expect((nextButton as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(nextButton);

    expect(await screen.findByText(/disk full/)).toBeTruthy();
    expect(openEditor).not.toHaveBeenCalled();
  });
});

describe('Editor saves and the cached book order', () => {
  it('marks the order stale when a save persists a category picked in the details panel', async () => {
    await renderSourceNote();
    const structureRevisionBefore = useBookOrderStore.getState().structureRevision;
    // The panel's edit lands in the editor's note before the save that writes it.
    act(() => { mocks.metaPanelOnChange.current!({ ...unlockedNote(), categories: ['Fiction'] }); });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalled());
    await waitFor(() => expect(useBookOrderStore.getState().structureRevision).toBeGreaterThan(structureRevisionBefore));
  });

  it('keeps the order fresh after a body-only save', async () => {
    const textarea = await renderSourceNote();
    const structureRevisionBefore = useBookOrderStore.getState().structureRevision;
    fireEvent.change(textarea, { target: { value: 'new words' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalled());
    expect(useBookOrderStore.getState().structureRevision).toBe(structureRevisionBefore);
  });
});

describe('Editor note switching', () => {
  it('flushes a dirty table under its own note id when switching notes', async () => {
    const view = render(<Editor noteId={TABLE_NOTE_A.id} initialMode="edit" />);
    const firstCell = await screen.findByDisplayValue('a1');
    fireEvent.change(firstCell, { target: { value: 'A edited' } });

    view.rerender(<Editor noteId={TABLE_NOTE_B.id} initialMode="edit" />);
    await screen.findByDisplayValue('b1');

    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalled());
    expect(mocks.saveTableData).toHaveBeenCalledWith(TABLE_NOTE_A.id, [['A edited', 'a2']], 'table-a-revision-loaded');
    expect(mocks.saveTableData.mock.calls.every(([id]) => id === TABLE_NOTE_A.id)).toBe(true);
    const savedIdTitlePairs = mocks.updateNote.mock.calls.map(([savedNote]) => [savedNote.id, savedNote.title]);
    expect(savedIdTitlePairs).toEqual([[TABLE_NOTE_A.id, 'Table A']]);
  });
});

describe('Editor final save on leaving a note', () => {
  it('tells core editing finished only after the final save lands', async () => {
    const view = render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    const textarea = await screen.findByDisplayValue('baseline body');
    const finalSave = deferred<NoteDto>();
    mocks.updateNote.mockImplementationOnce(() => finalSave.promise);
    fireEvent.change(textarea, { target: { value: 'typed just before leaving' } });

    view.unmount();
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.noteEditingFinished).not.toHaveBeenCalled();

    finalSave.resolve({ ...unlockedNote(), body: 'typed just before leaving' });
    await waitFor(() => expect(mocks.noteEditingFinished).toHaveBeenCalledWith(unlockedNote().id));
  });

  it('tells core editing finished right away when nothing is unsaved', async () => {
    const view = render(<Editor noteId={unlockedNote().id} initialMode="source" />);
    await screen.findByDisplayValue('baseline body');
    view.unmount();
    expect(mocks.noteEditingFinished).toHaveBeenCalledWith(unlockedNote().id);
    expect(mocks.updateNote).not.toHaveBeenCalled();
  });
});

describe('Editor table source mode', () => {
  async function openTableInSourceMode() {
    render(<Editor noteId={TABLE_NOTE_A.id} initialMode="edit" />);
    await screen.findByDisplayValue('a1');
    fireEvent.click(screen.getByRole('tab', { name: /^source$/i }));
    return (await screen.findByDisplayValue('a1,a2')) as HTMLTextAreaElement;
  }

  it('saves CSV typed in source mode', async () => {
    const textarea = await openTableInSourceMode();
    fireEvent.change(textarea, { target: { value: 'h1,h2\nv1,"v,2"' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalled());
    expect(mocks.saveTableData).toHaveBeenCalledWith(
      TABLE_NOTE_A.id,
      [['h1', 'h2'], ['v1', 'v,2']],
      'table-a-revision-loaded',
    );
  });

  it('keeps the table dirty and reports an error when the CSV cannot be parsed', async () => {
    const textarea = await openTableInSourceMode();
    fireEvent.change(textarea, { target: { value: 'a,"unterminated' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByText(/unterminated quote/i)).toBeTruthy();
    expect(mocks.saveTableData).not.toHaveBeenCalled();
    expect(unsavedChangesIndicator()).toBeTruthy();
  });
});

describe('Editor table cells vs. the CSV on disk', () => {
  async function openTableGrid() {
    render(<Editor noteId={TABLE_NOTE_A.id} initialMode="edit" />);
    return screen.findByDisplayValue('a1');
  }

  it('a title-only save does not rewrite the CSV', async () => {
    await openTableGrid();
    fireEvent.change(screen.getByDisplayValue('Table A'), { target: { value: 'Renamed' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    expect(mocks.updateNote.mock.calls[0][0].title).toBe('Renamed');
    expect(mocks.saveTableData).not.toHaveBeenCalled();
  });

  it('sends the revision returned by the previous save with the next one', async () => {
    const firstCell = await openTableGrid();
    fireEvent.change(firstCell, { target: { value: 'first' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(unsavedChangesIndicator()).toBeNull());

    fireEvent.change(screen.getByDisplayValue('first'), { target: { value: 'second' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalledTimes(2));
    expect(mocks.saveTableData.mock.calls[1][2]).toBe('revision-after-save');
  });

  async function editCellsIntoAStaleConflict() {
    const firstCell = await openTableGrid();
    mocks.saveTableData.mockRejectedValueOnce(
      new StaleTableDataError('the table changed on disk', 'revision-written-elsewhere'),
    );
    fireEvent.change(firstCell, { target: { value: 'my edit' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await screen.findByRole('button', { name: 'Overwrite with my version' });
  }

  it('a stale CSV keeps the draft on screen and unsaved, and offers reload or overwrite', async () => {
    await editCellsIntoAStaleConflict();

    expect(screen.getByDisplayValue('my edit')).toBeTruthy();
    expect(unsavedChangesIndicator()).toBeTruthy();
    expect(screen.getByRole('button', { name: /Reload table/ })).toBeTruthy();
    expect(mocks.updateNote).not.toHaveBeenCalled();
  });

  it('overwrite re-saves the draft against the revision now on disk', async () => {
    await editCellsIntoAStaleConflict();

    fireEvent.click(screen.getByRole('button', { name: 'Overwrite with my version' }));

    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalledTimes(2));
    expect(mocks.saveTableData.mock.calls[1]).toEqual([
      TABLE_NOTE_A.id, [['my edit', 'a2']], 'revision-written-elsewhere',
    ]);
    await waitFor(() => expect(unsavedChangesIndicator()).toBeNull());
    expect(screen.queryByRole('button', { name: 'Overwrite with my version' })).toBeNull();
  });

  it('reload shows the file on disk and does not write the CSV', async () => {
    await editCellsIntoAStaleConflict();
    mocks.readTableData.mockResolvedValueOnce({ rows: [['theirs', 'a2']], csv_revision: 'revision-written-elsewhere' });

    fireEvent.click(screen.getByRole('button', { name: /Reload table/ }));

    expect(await screen.findByDisplayValue('theirs')).toBeTruthy();
    await waitFor(() => expect(unsavedChangesIndicator()).toBeNull());
    expect(mocks.saveTableData).toHaveBeenCalledTimes(1);
  });

  // The same-task edit-then-save race is covered in useTableCellsSaveState.test.tsx: DOM events
  // are discrete, so React re-renders between them here.
  it('a cell edit typed while a save runs stays unsaved and is saved next time', async () => {
    const firstCell = await openTableGrid();
    const firstSave = deferred<string>();
    mocks.saveTableData.mockImplementationOnce(() => firstSave.promise);
    fireEvent.change(firstCell, { target: { value: 'first' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalledTimes(1));
    expect(mocks.saveTableData.mock.calls[0][1]).toEqual([['first', 'a2']]);

    fireEvent.change(screen.getByDisplayValue('first'), { target: { value: 'second' } });
    firstSave.resolve('revision-after-first-save');
    await waitFor(() => expect(screen.getByRole('button', { name: 'Save' })).toBeTruthy());
    // The first save must not have marked the later edit saved.
    expect(unsavedChangesIndicator()).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalledTimes(2));
    expect(mocks.saveTableData.mock.calls[1]).toEqual([
      TABLE_NOTE_A.id, [['second', 'a2']], 'revision-after-first-save',
    ]);
    await waitFor(() => expect(unsavedChangesIndicator()).toBeNull());
  });
});

describe('Editor locked table draft discard', () => {
  it('restores the rows on disk, so a later cell edit saves them and not an empty grid', async () => {
    render(<Editor noteId={LOCKED_TABLE_NOTE.id} initialMode="source" />);
    const textarea = await screen.findByDisplayValue('disk1,disk2');
    fireEvent.change(textarea, { target: { value: 'draft1,draft2' } });

    fireEvent.click(await screen.findByRole('button', { name: 'Discard draft' }));
    expect(await screen.findByDisplayValue('disk1,disk2')).toBeTruthy();
    expect(mocks.readTableData).toHaveBeenCalledTimes(2);

    fireEvent.click(screen.getByRole('tab', { name: /^edit$/i }));
    fireEvent.change(await screen.findByDisplayValue('disk1'), { target: { value: 'edited' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() => expect(mocks.saveTableData).toHaveBeenCalledTimes(1));
    expect(mocks.saveTableData).toHaveBeenCalledWith(
      LOCKED_TABLE_NOTE.id, [['edited', 'disk2']], 'table-locked-revision-loaded',
    );
  });
});

describe('Editor drawing save', () => {
  it('keeps the drawing dirty and reports the error when the export fails', async () => {
    mocks.drawingGetSvg.mockRejectedValueOnce(new Error('Drawing export failed: boom'));
    render(<Editor noteId={DRAWING_NOTE.id} initialMode="edit" />);
    const titleInput = await screen.findByDisplayValue('Sketch');
    fireEvent.change(titleInput, { target: { value: 'Sketch v2' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(await screen.findByText(/Drawing export failed: boom/)).toBeTruthy();
    expect(mocks.updateNote).not.toHaveBeenCalled();
    expect(unsavedChangesIndicator()).toBeTruthy();
  });
});
