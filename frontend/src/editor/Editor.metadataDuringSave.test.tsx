// Fields changed in the editor while a save is in flight: the copy the server returns describes
// the note as it was sent, so it must not undo them on screen, nor the trailing save on disk.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { MutableRefObject } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import type { NoteDto } from '../types';
import { deferred, installLocalStorageStub, unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  saveDrawingSvg: vi.fn<(id: string, svg: string) => Promise<NoteDto>>(),
  details: {
    current: null as null | {
      note: NoteDto; onChange: (next: NoteDto) => void; onPersistedChange: (persisted: NoteDto) => void;
    },
  },
}));

vi.mock('../lib/api', () => ({
  api: {
    getNote: mocks.getNote,
    updateNote: mocks.updateNote,
    saveDrawingSvg: mocks.saveDrawingSvg,
    noteEditingFinished: vi.fn(async () => {}),
    listCommentary: vi.fn(async () => []),
    listNotes: vi.fn(async () => []),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
  },
}));
vi.mock('../components/Icon', () => ({ Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span> }));
vi.mock('./MetaPanel', () => ({
  MetaPanel: (props: NonNullable<typeof mocks.details.current>) => {
    mocks.details.current = props;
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
vi.mock('./DrawingEditor', () => ({
  DrawingEditor: ({ getSvgRef }: { getSvgRef: MutableRefObject<(() => Promise<string | null>) | null> }) => {
    getSvgRef.current = async () => '<svg/>';
    return null;
  },
}));

const SERVER_UPDATED_AT = '2026-12-15T10:00:00Z';

/** What core answers: the note as sent, with its own timestamp. */
function asStored(sent: NoteDto, overrides: Partial<NoteDto> = {}): NoteDto {
  return {
    ...sent, ...overrides,
    metadata: { ...sent.metadata, dates: { ...sent.metadata.dates, updated: SERVER_UPDATED_AT } },
  };
}

function shownNote(): NoteDto {
  return mocks.details.current!.note;
}

function editNote(change: (note: NoteDto) => NoteDto) {
  act(() => mocks.details.current!.onChange(change(shownNote())));
}

/** The shortcut, not the button: the button is disabled while a save runs. */
function requestSave() {
  fireEvent.keyDown(screen.getByRole('textbox', { name: 'Note title' }), { key: 's', ctrlKey: true });
}

async function openNote(note: NoteDto) {
  mocks.getNote.mockResolvedValue(note);
  render(<Editor noteId={note.id} initialMode="source" />);
  return (await screen.findByRole('textbox', { name: 'Note title' })) as HTMLInputElement;
}

/** Starts a save of a title edit and holds it; `settle` answers it. */
async function holdTitleSave(titleField: HTMLInputElement) {
  const heldSave = deferred<NoteDto>();
  mocks.updateNote.mockReturnValueOnce(heldSave.promise);
  fireEvent.change(titleField, { target: { value: 'Typed title' } });
  requestSave();
  await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
  const sent = mocks.updateNote.mock.calls[0][0];
  return { sent, settle: (stored: NoteDto) => act(async () => { heldSave.resolve(stored); }) };
}

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  mocks.details.current = null;
  mocks.updateNote.mockImplementation(async (note) => asStored(note));
  useStore.setState({ editorFocusMode: false, pluginsLoaded: true, categories: [] });
});

describe('Fields edited while a save is in flight', () => {
  it('keeps them on screen and sends them in the trailing save', async () => {
    const save = await holdTitleSave(await openNote(unlockedNote({ categories: ['work', 'garden'] })));
    editNote((note) => ({
      ...note,
      categories: ['garden'],
      location: 'Tokyo',
      metadata: {
        ...note.metadata, status: 'active',
        classification: { ...note.metadata.classification, starred: true },
        dates: { ...note.metadata.dates, due: { date: '2026-12-20' } },
      },
    }));
    requestSave();
    await save.settle(asStored(save.sent));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(2));
    const trailing = mocks.updateNote.mock.calls[1][0];
    for (const note of [trailing, shownNote()]) {
      expect(note.categories).toEqual(['garden']);
      expect(note.location).toBe('Tokyo');
      expect(note.metadata.status).toBe('active');
      expect(note.metadata.classification.starred).toBe(true);
      expect(note.metadata.dates.due).toEqual({ date: '2026-12-20' });
    }
    expect(trailing.title).toBe('Typed title');
    // The server's own stamp is still adopted.
    expect(trailing.metadata.dates.updated).toBe(SERVER_UPDATED_AT);
  });

  it('still adopts a category the server took from the text', async () => {
    const save = await holdTitleSave(await openNote(unlockedNote({ categories: ['work'] })));
    editNote((note) => ({ ...note, categories: [] }));
    await save.settle(asStored(save.sent, { categories: ['work', 'idea'] }));
    expect(shownNote().categories).toEqual(['idea']);
  });

  it('keeps them when the server merged a concurrent change into the body', async () => {
    const save = await holdTitleSave(await openNote(unlockedNote({ categories: ['work'] })));
    editNote((note) => ({ ...note, categories: [] }));
    requestSave();
    await save.settle(asStored(save.sent, { body: 'baseline body\nfrom another device' }));

    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(2));
    const trailing = mocks.updateNote.mock.calls[1][0];
    expect(trailing.categories).toEqual([]);
    // The body this save sent is the ancestor, so core keeps the other device's text.
    expect(trailing.baseline_body).toBe('baseline body');
  });

  it('adopts the server copy as it is when nothing was edited meanwhile', async () => {
    const save = await holdTitleSave(await openNote(unlockedNote({ categories: ['work'] })));
    await save.settle(asStored(save.sent, { categories: ['idea'] }));
    expect(shownNote().categories).toEqual(['idea']);
  });

  it('keeps them after a failed save', async () => {
    const heldSave = deferred<NoteDto>();
    const title = await openNote(unlockedNote({ categories: ['work'] }));
    mocks.updateNote.mockReturnValueOnce(heldSave.promise);
    fireEvent.change(title, { target: { value: 'Typed title' } });
    requestSave();
    editNote((note) => ({ ...note, categories: [] }));
    await act(async () => { heldSave.reject(new Error('disk full')); });
    expect(shownNote().categories).toEqual([]);
  });

  it('adopts a lock the server set without undoing an unsaved category edit', async () => {
    const stored = unlockedNote({ categories: ['work'] });
    await openNote(stored);
    editNote((note) => ({ ...note, categories: [] }));
    act(() => mocks.details.current!.onPersistedChange({
      ...stored, metadata: { ...stored.metadata, lifecycle: { lock: 'unlock_delay' } },
    }));
    expect(shownNote().categories).toEqual([]);
    expect(shownNote().metadata.lifecycle?.lock).toBe('unlock_delay');
  });

  it('a drawing save sends the fields edited since the last save, and keeps newer ones', async () => {
    const drawing = unlockedNote({ id: 'drawing-1', type: 'drawing', title: 'Sketch', body: '', categories: ['work'] });
    await openNote(drawing);
    // Writing the picture answers with the note still on disk, without the edited fields.
    mocks.saveDrawingSvg.mockResolvedValue(asStored(drawing));
    const heldSave = deferred<NoteDto>();
    mocks.updateNote.mockReturnValueOnce(heldSave.promise);
    editNote((note) => ({ ...note, categories: ['garden'] }));
    requestSave();
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalledTimes(1));
    const sent = mocks.updateNote.mock.calls[0][0];
    expect(sent.categories).toEqual(['garden']);

    editNote((note) => ({ ...note, location: 'Tokyo' }));
    await act(async () => { heldSave.resolve(asStored(sent)); });
    expect(shownNote().location).toBe('Tokyo');
    expect(shownNote().categories).toEqual(['garden']);
  });
});
