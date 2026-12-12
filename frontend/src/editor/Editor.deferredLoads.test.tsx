// The note body is the only thing a note switch waits for: whole-book reads (neighbours,
// commentary, sync activity, the note list) start after it paints, and never for a note the
// editor has already left.

import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { useEffect } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import type { BookInfo, NoteDto } from '../types';
import { useBookOrderStore } from '../lib/bookOrderStore';
import { deferred, installLocalStorageStub, unlockedNote } from './editorTestFixtures';
import { SECONDARY_LOAD_DELAY_AFTER_BODY_PAINT_MS } from './useDeferredNoteSecondaryLoads';

const calls = vi.hoisted(() => [] as string[]);
const mocks = vi.hoisted(() => ({
  getNote: vi.fn<() => Promise<NoteDto>>(),
}));

vi.mock('../lib/api', () => {
  const recorded = <T,>(name: string, value: T) => vi.fn(async () => { calls.push(name); return value; });
  return {
    api: {
      getNote: mocks.getNote,
      listNotes: recorded('listNotes', []),
      listNoteTitles: recorded('listNoteTitles', []),
      noteNeighbors: recorded('noteNeighbors', { previous: null, next: null }),
      noteEmbeddingDetails: recorded('noteEmbeddingDetails', null),
      listCommentary: recorded('listCommentary', []),
      noteSyncActivity: recorded('noteSyncActivity', null),
      policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
      noteEditingFinished: recorded('noteEditingFinished', undefined),
      renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => `<p>${markdown}</p>`),
      allCategories: vi.fn(async () => []),
      locationLookup: vi.fn(async () => []),
      updateNote: vi.fn(async (note: NoteDto) => note),
      bookOrder: recorded('bookOrder', []),
    },
  };
});

vi.mock('../components/Icon', () => ({ Icon: () => null }));
vi.mock('./MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('./CommentaryPanel', () => ({ CommentaryPanel: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown, onRendered }: { markdown: string; onRendered?: () => void }) => {
    useEffect(() => { onRendered?.(); }, [onRendered]);
    return <div>{markdown}</div>;
  },
}));

const SECONDARY_CALLS = ['bookOrder', 'listCommentary', 'noteSyncActivity'];

const secondaryCalls = () => calls.filter((call) => SECONDARY_CALLS.includes(call));

async function waitPastSecondaryLoadDelay() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, SECONDARY_LOAD_DELAY_AFTER_BODY_PAINT_MS + 100));
  });
}

describe('Editor deferred secondary loads', () => {
  beforeEach(() => {
    cleanup();
    installLocalStorageStub();
    vi.clearAllMocks();
    calls.length = 0;
    useStore.setState({ pluginsLoaded: true, editorFocusMode: false, book: { path: '/books/open' } as BookInfo });
    useBookOrderStore.setState({ bookPath: null, order: null, orderStructureRevision: -1, structureRevision: 0 });
  });

  it('fires no secondary call before get_note resolves, then runs them one by one', async () => {
    const pendingNote = deferred<NoteDto>();
    mocks.getNote.mockReturnValue(pendingNote.promise);
    render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    await waitPastSecondaryLoadDelay();
    expect(secondaryCalls()).toEqual([]);

    await act(async () => { pendingNote.resolve(unlockedNote({ body: 'shown body' })); });
    expect(await screen.findByText('shown body')).toBeTruthy();
    await waitFor(() => expect(secondaryCalls()).toEqual(SECONDARY_CALLS));
    expect(calls).not.toContain('noteEmbeddingDetails');
    // Note lists are read on first need (autocomplete, position picker, merge), not on open.
    expect(calls).not.toContain('listNotes');
    expect(calls).not.toContain('listNoteTitles');
  });

  it('drops secondary loads when the editor unmounts before they start', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ body: 'shown body' }));
    const view = render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    expect(await screen.findByText('shown body')).toBeTruthy();
    view.unmount();
    await waitPastSecondaryLoadDelay();
    expect(secondaryCalls()).toEqual([]);
  });
});

describe('Editor Back', () => {
  beforeEach(() => {
    cleanup();
    installLocalStorageStub();
    vi.clearAllMocks();
    calls.length = 0;
    useStore.setState({ pluginsLoaded: true, editorFocusMode: false });
  });

  it('tells core editing finished once, from the unmount, not from Back as well', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote({ body: 'shown body' }));
    const view = render(<Editor noteId={unlockedNote().id} initialMode="read" />);
    expect(await screen.findByText('shown body')).toBeTruthy();

    await act(async () => { screen.getByRole('button', { name: /^Back to / }).click(); });
    expect(calls).not.toContain('noteEditingFinished');
    view.unmount();
    expect(calls.filter((call) => call === 'noteEditingFinished')).toHaveLength(1);
  });
});
