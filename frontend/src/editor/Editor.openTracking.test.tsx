// Every open route ends in the editor's mount-time load, so that is where a note open is
// recorded for the Notebox Evergreen/Dusty badges: once per opened note, not per StrictMode rerun.

import { StrictMode } from 'react';
import { cleanup, render, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import type { NoteDto } from '../types';
import { installLocalStorageStub, unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id?: string) => Promise<NoteDto>>(),
  recordNoteOpen: vi.fn(async () => {}),
}));

vi.mock('../lib/noteboxBadgesApi', () => ({
  noteboxBadgesApi: { recordNoteOpen: mocks.recordNoteOpen, noteboxBadges: vi.fn(async () => ({})) },
}));

vi.mock('../lib/api', () => {
  const empty = <T,>(value: T) => vi.fn(async () => value);
  return {
    api: {
      getNote: mocks.getNote,
      listNotes: empty([]),
      listNoteTitles: empty([]),
      noteNeighbors: empty({ previous: null, next: null }),
      noteEmbeddingDetails: empty(null),
      listCommentary: empty([]),
      noteSyncActivity: empty(null),
      policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24 })),
      noteEditingFinished: empty(undefined),
      renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => `<p>${markdown}</p>`),
      allCategories: empty([]),
      locationLookup: empty([]),
      updateNote: vi.fn(async (note: NoteDto) => note),
      bookOrder: empty([]),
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
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

describe('Editor open tracking', () => {
  beforeEach(() => {
    cleanup();
    installLocalStorageStub();
    localStorage.clear();
    vi.clearAllMocks();
    useStore.setState({ editorFocusMode: false, pluginsLoaded: true });
  });

  it('records each opened note once, even when StrictMode reruns the load', async () => {
    const first = unlockedNote();
    const second = unlockedNote({ id: 'note-second-01j00000000000000000000001', title: 'Second' });
    mocks.getNote.mockImplementation(async () => first);
    const view = render(<StrictMode><Editor noteId={first.id} initialMode="read" /></StrictMode>);
    await waitFor(() => expect(mocks.recordNoteOpen).toHaveBeenCalledWith(first.id));
    await waitFor(() => expect(mocks.getNote).toHaveBeenCalledTimes(2));
    expect(mocks.recordNoteOpen).toHaveBeenCalledTimes(1);

    // Prev/Next swaps the note in the same editor: the next note counts too.
    mocks.getNote.mockImplementation(async () => second);
    view.rerender(<StrictMode><Editor noteId={second.id} initialMode="read" /></StrictMode>);
    await waitFor(() => expect(mocks.recordNoteOpen).toHaveBeenCalledWith(second.id));
    expect(mocks.recordNoteOpen).toHaveBeenCalledTimes(2);
  });
});
