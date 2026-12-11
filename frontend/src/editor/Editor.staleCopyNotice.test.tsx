// A body restored from an older copy must be flagged to the user on load: saving re-encrypts it,
// so the notice is the only prompt to check it first.

import { cleanup, render, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Editor } from './Editor';
import { useStore } from '../lib/store';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import type { BookInfo, NoteDto } from '../types';
import { installLocalStorageStub, unlockedNote } from './editorTestFixtures';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id?: string) => Promise<NoteDto>>(),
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

const STALE_COPY_NOTICE_TEXT = /recovered from an older copy/;

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  useStore.setState({ pluginsLoaded: true, editorFocusMode: false, book: { path: '/books/open' } as BookInfo });
  useWorkspaceNoticeStore.setState({ notice: null });
});

describe('Editor stale-copy recovery notice', () => {
  it('raises a workspace notice for the open book when the body came from an older copy', async () => {
    mocks.getNote.mockResolvedValue({ ...unlockedNote(), body_recovered_from_stale_copy: true });

    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    await waitFor(() => expect(useWorkspaceNoticeStore.getState().notice).not.toBeNull());
    const notice = useWorkspaceNoticeStore.getState().notice!;
    expect(notice.bookPath).toBe('/books/open');
    expect(notice.message).toMatch(STALE_COPY_NOTICE_TEXT);
    expect(notice.message).toMatch(/Check it before editing/);
  });

  it('raises no notice for an ordinary load', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());

    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    await waitFor(() => expect(mocks.getNote).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(useWorkspaceNoticeStore.getState().notice).toBeNull();
  });

  it('clears the notice once a different note loads', async () => {
    const recoveredNote = { ...unlockedNote(), body_recovered_from_stale_copy: true };
    const otherNote = unlockedNote({ id: 'note-other-01j00000000000000000000000', title: 'Other' });
    mocks.getNote.mockImplementation(async (id?: string) => (id === otherNote.id ? otherNote : recoveredNote));

    const { rerender } = render(<Editor noteId={recoveredNote.id} initialMode="read" />);
    await waitFor(() => expect(useWorkspaceNoticeStore.getState().notice?.noteId).toBe(recoveredNote.id));

    rerender(<Editor noteId={otherNote.id} initialMode="read" />);
    await waitFor(() => expect(useWorkspaceNoticeStore.getState().notice).toBeNull());
  });

  it('keeps a notice that is not tied to a note when another note loads', async () => {
    mocks.getNote.mockResolvedValue(unlockedNote());
    useWorkspaceNoticeStore.getState().showWorkspaceNotice('/books/open', 'Book-wide notice');

    render(<Editor noteId={unlockedNote().id} initialMode="read" />);

    await waitFor(() => expect(mocks.getNote).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(useWorkspaceNoticeStore.getState().notice?.message).toBe('Book-wide notice');
  });
});
