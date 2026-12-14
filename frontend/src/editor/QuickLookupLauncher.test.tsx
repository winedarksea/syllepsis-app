import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NoteDto, SearchHit, SearchResults } from '../types';
import type { NoteLinkInsertionTarget } from './noteLinkInsertion';
import { useQuickLookupLauncher } from './QuickLookupLauncher';

const mocks = vi.hoisted(() => ({
  search: vi.fn<(query: string) => Promise<SearchResults>>(),
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  renderNoteMarkdown: vi.fn(async () => '<p>Wand pointing.</p>'),
}));
vi.mock('../lib/api', () => ({
  api: { search: mocks.search, getNote: mocks.getNote, renderNoteMarkdown: mocks.renderNoteMarkdown },
}));

const CURRENT_NOTE_ID = 'note-draft-01';

function hit(noteId: string, title: string): SearchHit {
  return {
    note_id: noteId, title, summary: '', snippet: '', first_line: '', categories: [], score: 1, relevance: 0.74,
    ranking_signals: { exact: 1, bm25: 0, vector: 0, total: 1, vector_similarity: 0 },
    object_type: 'note', classification: 'note', updated: '2026-12-01T00:00:00Z', starred: false,
    body_len: 10, status: null, archived: false, marked_for_deletion_at: null,
    passages: [{ heading: 'Setup', heading_slug: 'setup', excerpt: 'Wand pointing', quote: 'Wand pointing', match_kind: 'literal' }],
    source: null,
  } as SearchHit;
}

function fakeTarget() {
  return {
    restoreCaret: vi.fn<NoteLinkInsertionTarget['restoreCaret']>(),
    insertNoteLink: vi.fn<NoteLinkInsertionTarget['insertNoteLink']>(() => true),
  };
}

const launcherHandle = { open: (_target: NoteLinkInsertionTarget | null) => {} };
function Harness() {
  const { openQuickLookup, quickLookupElement } = useQuickLookupLauncher(CURRENT_NOTE_ID);
  useEffect(() => { launcherHandle.open = openQuickLookup; }, [openQuickLookup]);
  return quickLookupElement;
}

/** rAF callbacks (restore / insert run after the dialog hands focus back). */
async function flushFrames() {
  await act(async () => { await new Promise((resolve) => requestAnimationFrame(() => resolve(null))); });
}

async function openAndSearch(target: NoteLinkInsertionTarget | null, query: string) {
  render(<Harness />);
  act(() => launcherHandle.open(target));
  fireEvent.change(screen.getByRole('combobox', { name: 'Find a note' }), { target: { value: query } });
  await screen.findByRole('option', { name: /Response method/ });
}

describe('note lookup while writing', () => {
  beforeEach(() => {
    mocks.search.mockResolvedValue({
      hits: [hit(CURRENT_NOTE_ID, 'The draft itself'), hit('note-response-02', 'Response method')],
      facets: [],
    } as SearchResults);
    mocks.getNote.mockResolvedValue({
      id: 'note-response-02', title: 'Response method', summary: '', body: 'Wand pointing.', type: 'note',
      pin_locked: false, unlocked: false, metadata: {},
    } as NoteDto);
  });
  afterEach(() => { cleanup(); vi.clearAllMocks(); });

  it('searches words only and leaves the note being written out of the results', async () => {
    await openAndSearch(fakeTarget(), 'response');
    expect(mocks.search).toHaveBeenCalledWith('response', expect.anything(), { lexicalOnly: true });
    expect(screen.queryByRole('option', { name: /The draft itself/ })).toBeNull();
    expect(screen.getByRole('option', { name: /Setup · Wand pointing/ })).toBeTruthy();
  });

  it('Ctrl/Cmd+Enter inserts a titled link at the saved caret', async () => {
    const target = fakeTarget();
    await openAndSearch(target, 'response');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter', ctrlKey: true });
    await flushFrames();
    expect(target.insertNoteLink).toHaveBeenCalledWith({ linkText: 'Response method', noteId: 'note-response-02' });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('Enter peeks; closing the peek returns to the lookup with the query kept', async () => {
    const target = fakeTarget();
    await openAndSearch(target, 'response');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
    await screen.findByRole('dialog', { name: 'Response method' });
    expect(target.insertNoteLink).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect((screen.getByRole('combobox') as HTMLInputElement).value).toBe('response');
  });

  it('the peek offers Insert link for the peeked note', async () => {
    const target = fakeTarget();
    await openAndSearch(target, 'response');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('button', { name: 'Insert link' }));
    await flushFrames();
    expect(target.insertNoteLink).toHaveBeenCalledWith({ linkText: 'Response method', noteId: 'note-response-02' });
  });

  it('the peek on a source note inserts a citation naming the source and its pages', async () => {
    mocks.getNote.mockResolvedValue({
      id: 'note-response-02', title: 'Response method', summary: '', body: 'Wand pointing.', type: 'note',
      pin_locked: false, unlocked: false,
      metadata: { origin: { source: { source_id: '01jf3k6w0000000000000000cd', title: 'Chen et al.', kind: 'pdf', page_start: 12 } } },
    } as NoteDto);
    const target = fakeTarget();
    await openAndSearch(target, 'response');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('button', { name: 'Insert citation' }));
    await flushFrames();
    expect(target.insertNoteLink).toHaveBeenCalledWith({ linkText: 'Chen et al., p. 12', noteId: 'note-response-02' });
  });

  it('a peeked PIN-locked note is linked with a neutral label, never its title', async () => {
    mocks.getNote.mockResolvedValue({
      id: 'note-response-02', title: 'Response method', summary: '', body: '', type: 'note',
      pin_locked: true, unlocked: false, metadata: {},
    } as NoteDto);
    const target = fakeTarget();
    await openAndSearch(target, 'response');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter' });
    await screen.findByText(/PIN-locked/);
    fireEvent.click(screen.getByRole('button', { name: 'Insert link' }));
    await flushFrames();
    expect(target.insertNoteLink).toHaveBeenCalledWith({ linkText: 'Locked note', noteId: 'note-response-02' });
  });

  it('labels an untitled hit by its first line, the same rule as @ and Copy link', async () => {
    mocks.search.mockResolvedValue({
      hits: [{ ...hit('note-untitled-03', ''), first_line: 'pump check', summary: 'Pump calibration notes' }, hit('note-response-02', 'Response method')],
      facets: [],
    } as SearchResults);
    const target = fakeTarget();
    await openAndSearch(target, 'pump');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter', ctrlKey: true });
    await flushFrames();
    expect(target.insertNoteLink).toHaveBeenCalledWith({ linkText: 'pump check', noteId: 'note-untitled-03' });
  });

  it('Escape goes back to the caret without inserting', async () => {
    const target = fakeTarget();
    await openAndSearch(target, 'response');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Escape' });
    await flushFrames();
    expect(target.restoreCaret).toHaveBeenCalledTimes(1);
    expect(target.insertNoteLink).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('says so instead of guessing when the caret is gone', async () => {
    const target = fakeTarget();
    target.insertNoteLink.mockReturnValue(false);
    const { useToastStore } = await import('../lib/toastStore');
    useToastStore.setState({ queuedToasts: [] });
    await openAndSearch(target, 'response');
    fireEvent.keyDown(screen.getByRole('combobox'), { key: 'Enter', ctrlKey: true });
    await flushFrames();
    await waitFor(() => expect(useToastStore.getState().queuedToasts[0]?.message).toMatch(/no link was inserted/));
  });

  it('without a caret, offers lookup and peek but no insert', async () => {
    await openAndSearch(null, 'response');
    expect(screen.queryByRole('button', { name: 'Insert link' })).toBeNull();
  });
});
