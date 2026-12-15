import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { createRef, type ComponentProps } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EMPTY_READING_TRAIL } from '../../lib/readingTrail';
import { useStore } from '../../lib/store';
import type { NoteBacklink, NoteDto, RelatedNote } from '../../types';
import { unlockedNote } from '../editorTestFixtures';
import { EditorRail, type EditorRailCommentary } from './EditorRail';
import { LOCKED_NOTE_RAIL_NOTICE } from './editorRailConfig';

type EditorRailProps = ComponentProps<typeof EditorRail>;

const ULID_LINKED = '01jh5k3q2x9y8w7v6t5s4r3q2p';
const LINKED_NOTE_ID = `note-method-${ULID_LINKED}`;
const RENAMED_LINKED_NOTE_ID = `note-pointing-${ULID_LINKED}`;

const mocks = vi.hoisted(() => ({
  relatedNotes: vi.fn<(id: string) => Promise<RelatedNote[]>>(),
  noteBacklinks: vi.fn<(id: string) => Promise<NoteBacklink[]>>(),
  resolveNoteLink: vi.fn<(id: string) => Promise<string | null>>(),
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  listCommentary: vi.fn(async () => []),
  listNoteTitles: vi.fn(async () => []),
  renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown: string }) => `<p>${markdown}</p>`),
}));

vi.mock('../../lib/api', () => ({ api: mocks }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));

const JOURNAL = unlockedNote({
  id: 'journal', title: 'Journal', categories: ['trials'],
  body: `## Trial 14\nAngle.\n\n## Trial 17\nSee [Method](syllepsis://note/${LINKED_NOTE_ID}).`,
});

function commentaryProps(overrides: Partial<EditorRailCommentary> = {}): EditorRailCommentary {
  return {
    open: false, count: 0, focusId: null, onOpen: vi.fn(), onClose: vi.fn(), onApplied: vi.fn(),
    prepareForApply: async () => null, onCountChange: vi.fn(), unlockDelayHours: 24,
    textForFactCheck: null, saveEditorTextFirst: async () => true,
    ...overrides,
  };
}

const noHeadingMenuItems = () => [];

function renderRail({ docked = true, headingMenuItems = noHeadingMenuItems as EditorRailProps['headingMenuItems'], commentary = commentaryProps(), editorContainer = createRef<HTMLElement>() } = {}) {
  return render(
    <EditorRail
      docked={docked} note={JOURNAL} mode="read" bodyMarkdown={JOURNAL.body} currentBody={JOURNAL.body}
      editorContainerRef={editorContainer} headingMenuItems={headingMenuItems} commentary={commentary}
    />,
  );
}

describe('EditorRail', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // jsdom does not lay out, so it has no scrollIntoView; opening commentary scrolls to it.
    HTMLElement.prototype.scrollIntoView = vi.fn();
    mocks.relatedNotes.mockResolvedValue([
      { note_id: 'setup', title: 'Speaker setup', summary: '', categories: ['trials'], similarity: 0.9, raw_similarity: 0.9, shares_category: true },
      { note_id: 'hearing', title: 'Hearing basics', summary: '', categories: [], similarity: 0.7, raw_similarity: 0.7, shares_category: false },
    ]);
    mocks.noteBacklinks.mockResolvedValue([{ note_id: 'plan', title: 'Study plan', excerpt: 'Read the journal first.' }]);
    mocks.resolveNoteLink.mockResolvedValue(RENAMED_LINKED_NOTE_ID);
    mocks.getNote.mockImplementation(async (id) => unlockedNote({ id, title: `Peeked ${id}`, body: 'Peek body' }));
    useStore.setState({ view: 'editor', editingNoteId: 'journal', editingMode: 'read', readingTrail: EMPTY_READING_TRAIL });
  });
  afterEach(cleanup);

  it('docks Outline, Related, Links and Commentary beside the note', async () => {
    renderRail();
    const rail = screen.getByRole('complementary', { name: 'Note outline and connections' });
    for (const section of ['Outline', 'Related', 'Links']) {
      expect(within(rail).getByRole('region', { name: section })).toBeTruthy();
    }
    expect(within(rail).getByRole('button', { name: 'Trial 17' })).toBeTruthy();
    expect(await within(rail).findByRole('button', { name: 'Peek Speaker setup: Shares #trials' })).toBeTruthy();
    expect(within(rail).getByRole('button', { name: 'Peek Hearing basics: Similar in meaning' })).toBeTruthy();
    expect(await within(rail).findByText('Read the journal first.')).toBeTruthy();
    expect(within(rail).getByRole('button', { name: 'Peek Method' })).toBeTruthy();
    expect(within(rail).getByRole('button', { name: 'Show commentary' })).toBeTruthy();
  });

  it('peeks a related note and Open keeps this note on the reading trail', async () => {
    renderRail();
    fireEvent.click(await screen.findByRole('button', { name: 'Peek Speaker setup: Shares #trials' }));
    const peek = await screen.findByRole('dialog', { name: 'Peeked setup' });
    expect(useStore.getState().editingNoteId).toBe('journal');
    fireEvent.click(within(peek).getByRole('button', { name: 'Open' }));
    expect(useStore.getState().editingNoteId).toBe('setup');
    expect(useStore.getState().readingTrail.entries.at(-1)).toMatchObject({ kind: 'note', noteId: 'journal' });
  });

  it('keeps an open peek when the rail undocks, and a closed one stays closed when it docks again', async () => {
    const railElement = (docked: boolean) => (
      <EditorRail
        docked={docked} note={JOURNAL} mode="read" bodyMarkdown={JOURNAL.body} currentBody={JOURNAL.body}
        editorContainerRef={createRef<HTMLElement>()} headingMenuItems={noHeadingMenuItems} commentary={commentaryProps()}
      />
    );
    const { rerender } = render(railElement(true));
    fireEvent.click(await screen.findByRole('button', { name: 'Peek Speaker setup: Shares #trials' }));
    await screen.findByRole('dialog', { name: 'Peeked setup' });
    rerender(railElement(false));
    const peek = await screen.findByRole('dialog', { name: 'Peeked setup' });
    fireEvent.click(within(peek).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    rerender(railElement(true));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('says the outline and links are hidden while the note is PIN-locked', () => {
    render(
      <EditorRail
        docked note={JOURNAL} mode="read" bodyMarkdown={null} currentBody=""
        editorContainerRef={createRef<HTMLElement>()} headingMenuItems={noHeadingMenuItems} commentary={commentaryProps()}
      />,
    );
    expect(screen.getAllByText(LOCKED_NOTE_RAIL_NOTICE)).toHaveLength(2);
    expect(screen.queryByText(/No headings/)).toBeNull();
    expect(screen.queryByText('This note links to no other notes.')).toBeNull();
  });

  it('resolves a written link before peeking, so a renamed note still opens', async () => {
    renderRail();
    fireEvent.click(screen.getByRole('button', { name: 'Peek Method' }));
    expect(await screen.findByRole('dialog', { name: `Peeked ${RENAMED_LINKED_NOTE_ID}` })).toBeTruthy();
    expect(mocks.resolveNoteLink).toHaveBeenCalledWith(LINKED_NOTE_ID);
  });

  it('scrolls the note to an outline heading by its slug', () => {
    const editorContainer = createRef<HTMLElement>() as { current: HTMLElement | null };
    const container = document.createElement('div');
    container.innerHTML = '<div class="editor-read-body"><h2>Trial 14</h2><p>a</p><h2>Trial 17</h2></div>';
    const trial17 = container.querySelectorAll('h2')[1];
    const scrollIntoView = vi.fn();
    trial17.scrollIntoView = scrollIntoView;
    editorContainer.current = container;
    renderRail({ editorContainer });
    fireEvent.click(screen.getByRole('button', { name: 'Trial 17' }));
    expect(scrollIntoView).toHaveBeenCalledWith({ block: 'start' });
  });

  it('gives each outline heading a menu for that heading, by position', () => {
    const splitBefore = vi.fn();
    renderRail({
      headingMenuItems: (heading) => [{ key: 'split', label: 'Split before this heading…', onSelect: () => splitBefore(heading) }],
    });
    fireEvent.click(screen.getByRole('button', { name: 'Actions for Trial 17' }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'Split before this heading…' }));
    expect(splitBefore).toHaveBeenCalledExactlyOnceWith({ headingIndex: 1, outlinedBody: JOURNAL.body });
  });

  it('docks open commentary in the rail and offers a fact-check when there is none', async () => {
    renderRail({ commentary: commentaryProps({ open: true }) });
    const rail = screen.getByRole('complementary', { name: 'Note outline and connections' });
    const panel = within(rail).getByRole('complementary', { name: 'Commentary' });
    expect(panel.className).toContain('commentary-panel--docked');
    expect(await within(panel).findByRole('button', { name: 'Run fact-check' })).toBeTruthy();
  });

  it('keeps the narrow layout: no rail, commentary as the overlay panel', async () => {
    const { container } = renderRail({ docked: false, commentary: commentaryProps({ open: true }) });
    expect(screen.queryByRole('complementary', { name: 'Note outline and connections' })).toBeNull();
    const panel = screen.getByRole('complementary', { name: 'Commentary' });
    expect(panel.className).not.toContain('commentary-panel--docked');
    expect(container.querySelector('.editor-rail')).toBeNull();
    await waitFor(() => expect(mocks.listCommentary).toHaveBeenCalled());
    expect(mocks.relatedNotes).not.toHaveBeenCalled();
  });

  it('renders nothing narrow while commentary is closed', () => {
    const { container } = renderRail({ docked: false });
    expect(container.childElementCount).toBe(0);
  });
});
