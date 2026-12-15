// A fact-check is compared with the note's stored text. Edit mode swaps the body for its exported
// markdown, which may differ in bytes though nobody typed, and that must not count as a change.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { $createParagraphNode, $createTextNode, $getRoot, type LexicalEditor } from 'lexical';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useStore } from '../lib/store';
import type { CommentarySummary, NoteDto } from '../types';
import { Editor } from './Editor';
import { installLocalStorageStub, lockedNote, unlockedNote } from './editorTestFixtures';
import { FACT_CHECK_STALE_BADGE } from './factCheckFreshness';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  updateNote: vi.fn<(note: NoteDto) => Promise<NoteDto>>(),
  listCommentary: vi.fn<(id: string) => Promise<CommentarySummary[]>>(),
}));

vi.mock('../lib/api', () => ({
  api: {
    ...mocks,
    listNotes: vi.fn(async () => []),
    listNoteTitles: vi.fn(async () => []),
    noteNeighbors: vi.fn(async () => ({})),
    noteEditingFinished: vi.fn(async () => {}),
    policyOverview: vi.fn(async () => ({ unlock_delay_hours: 24, confirmation_delay_hours: 24 })),
    noteSyncActivity: vi.fn(async () => null),
    allCategories: vi.fn(async () => []),
    locationLookup: vi.fn(async () => []),
  },
}));
vi.mock('../components/Icon', () => ({ Icon: () => null }));
vi.mock('./MetaPanel', () => ({ MetaPanel: () => null }));
vi.mock('./LlmToolsMenu', () => ({ LlmToolsMenu: () => null }));
vi.mock('../components/RelatedCarousel', () => ({ RelatedCarousel: () => null }));
vi.mock('./OverlapBanner', () => ({ OverlapBanner: () => null }));
vi.mock('./DrawingEditor', () => ({ DrawingEditor: () => null }));
vi.mock('../components/MarkdownRenderer', () => ({
  MarkdownRenderer: ({ markdown }: { markdown: string }) => <div>{markdown}</div>,
}));

/** The unclosed fence is closed when Edit exports the body. */
const STORED_BODY = 'Levels:\n\n```\n62 dB';
const STORED_BODY_SHA256 = '85ae5d866542b75f60998bc26a5133862545d65745cdcdf15344b77637eb9ea7';
const EDITED_TEXT = 'A new claim.';
const FRESH_NOTICE = /has not changed since/;

const checkOfNote: CommentarySummary = {
  id: 'check-1', title: 'Fact-check', body: 'Looks sound.', sealed: false,
  created: '2026-12-01T00:00:00Z', updated: '2026-12-01T00:00:00Z',
  metadata: {
    parent_note_id: 'note', kind: 'fact_check', status: 'open', source: 'ai', target_field: null, task: 'fact_check',
    fact_check_passed: true, fact_checked_text_sha256: STORED_BODY_SHA256,
  },
};

const bodyEditor = () => (document.querySelector('[data-lexical-editor]') as { __lexicalEditor?: LexicalEditor } | null)?.__lexicalEditor;

async function openInEditWithCheckShown(note: NoteDto): Promise<LexicalEditor> {
  mocks.getNote.mockImplementation(async () => ({ ...note }));
  useStore.setState({ commentaryFocusId: checkOfNote.id });
  render(<Editor noteId={note.id} initialMode="edit" />);
  await waitFor(() => expect(bodyEditor()?.read(() => $getRoot().getTextContent())).toContain('62 dB'));
  await screen.findByText(FRESH_NOTICE);
  return bodyEditor()!;
}

const SETTLE_STEP_MILLISECONDS = 600;
/** Outlasts the body's coalescing delay, then the re-hash delay: `act` holds back the render in
 * between, so each needs a step of its own. */
const letBodyAndHashSettle = async () => {
  for (let step = 0; step < 3; step += 1) {
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, SETTLE_STEP_MILLISECONDS)); });
  }
};
const appendParagraph = (editor: LexicalEditor) => act(async () => {
  editor.update(() => { $getRoot().append($createParagraphNode().append($createTextNode(EDITED_TEXT))); });
});

beforeEach(() => {
  cleanup();
  installLocalStorageStub();
  vi.clearAllMocks();
  mocks.updateNote.mockImplementation(async (note) => ({ ...note }));
  mocks.listCommentary.mockResolvedValue([checkOfNote]);
  useStore.setState({ pluginsLoaded: true, closeEditor: vi.fn(), openEditor: vi.fn() });
});

describe('a fact-check beside a note open in Edit', () => {
  it('stays current while nobody edits, through Source and Read too', async () => {
    await openInEditWithCheckShown(unlockedNote({ body: STORED_BODY }));
    await letBodyAndHashSettle();
    expect(screen.queryByText(FACT_CHECK_STALE_BADGE)).toBeNull();
    for (const mode of ['Source', 'Read', 'Edit']) {
      fireEvent.click(screen.getByRole('tab', { name: mode, hidden: true }));
      await letBodyAndHashSettle();
      expect(screen.queryByText(FACT_CHECK_STALE_BADGE), mode).toBeNull();
      expect(screen.getByText(FRESH_NOTICE)).toBeTruthy();
    }
    expect(mocks.updateNote).not.toHaveBeenCalled();
  }, 15_000);

  it('asks for a new check after a real edit, before and after it is saved', async () => {
    const editor = await openInEditWithCheckShown(unlockedNote({ body: STORED_BODY }));
    await appendParagraph(editor);
    expect(await screen.findByText(FACT_CHECK_STALE_BADGE, undefined, { timeout: 3000 })).toBeTruthy();
    await waitFor(() => expect(mocks.updateNote).toHaveBeenCalled(), { timeout: 5000 });
    await letBodyAndHashSettle();
    expect(screen.getByText(FACT_CHECK_STALE_BADGE)).toBeTruthy();
  }, 15_000);

  it('sees an edit made before the opened body was first exported', async () => {
    mocks.getNote.mockImplementation(async () => unlockedNote({ body: STORED_BODY }));
    useStore.setState({ commentaryFocusId: checkOfNote.id });
    render(<Editor noteId={unlockedNote().id} initialMode="edit" />);
    await waitFor(() => expect(bodyEditor()?.read(() => $getRoot().getTextContent())).toContain('62 dB'));
    await appendParagraph(bodyEditor()!);
    expect(await screen.findByText(FACT_CHECK_STALE_BADGE, undefined, { timeout: 3000 })).toBeTruthy();
  }, 15_000);

  it('compares the stored text of a lifecycle-locked note, not the draft of a proposal', async () => {
    const editor = await openInEditWithCheckShown({ ...lockedNote(), body: STORED_BODY });
    await appendParagraph(editor);
    await letBodyAndHashSettle();
    expect(screen.queryByText(FACT_CHECK_STALE_BADGE)).toBeNull();
  }, 15_000);
});
