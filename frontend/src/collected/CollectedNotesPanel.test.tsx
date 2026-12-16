import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NoteDto } from '../types';

const api = vi.hoisted(() => ({
  allCategories: vi.fn(), resolveNoteLink: vi.fn(), getNote: vi.fn(), createNote: vi.fn(), readTableData: vi.fn(), renderNoteMarkdown: vi.fn(),
}));
vi.mock('../lib/api', () => ({ api }));

import { useStore } from '../lib/store';
import { collectableNote, collectedPassage, JOURNAL_BODY } from './collectedNotesTestFixtures';
import { CollectedNotesButton } from './CollectedNotesButton';
import { CollectedNotesPanelHost } from './CollectedNotesPanel';
import { addCollectedEntry, openCollectedNotesPanel, useCollectedNotesStore } from './collectedNotesStore';

const notes = new Map<string, NoteDto>();
const listedTitles = () => within(screen.getByRole('list', { name: 'Collected notes' }))
  .getAllByRole('heading', { level: 3 }).map((heading) => heading.textContent);

async function openPanel() {
  render(<><CollectedNotesButton /><CollectedNotesPanelHost /></>);
  fireEvent.click(screen.getByRole('button', { name: /^Collected this session · / }));
  await screen.findByRole('button', { name: /^Draft with / });
}

describe('CollectedNotesPanel', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useStore.getState().closeBook();
    useStore.getState().setBook({ name: 'A', path: '/books/a', book_id: 'a', open_warning: null });
    notes.clear();
    notes.set('method', collectableNote('method', 'Response method', { body: 'Participants point a wand.' }));
    notes.set('arc', collectableNote('arc', 'Arc geometry', { type: 'table' }));
    notes.set('journal', collectableNote('journal', 'Journal', { body: JOURNAL_BODY }));
    api.allCategories.mockResolvedValue([]);
    api.renderNoteMarkdown.mockResolvedValue('');
    api.resolveNoteLink.mockImplementation(async (id: string) => id);
    api.getNote.mockImplementation(async (id: string) => notes.get(id));
    api.readTableData.mockResolvedValue({ rows: [['Speaker', 'Azimuth'], ['S1', '-90'], ['S7', '0']], csv_revision: 'r' });
    addCollectedEntry({ noteId: 'method', origin: 'graph' });
    addCollectedEntry({ noteId: 'arc', origin: 'related', searchQuery: 's7' });
    addCollectedEntry({ noteId: 'journal', origin: 'search', passage: collectedPassage(), searchQuery: 'bias' });
  });
  afterEach(cleanup);

  it('shows each entry with its origin and an excerpt, the matching row for a table', async () => {
    await openPanel();
    expect(listedTitles()).toEqual(['Response method', 'Arc geometry', 'Journal › Trial 17']);
    expect(screen.getByText('My note · From Graph')).toBeTruthy();
    expect(screen.getByText('Participants point a wand.')).toBeTruthy();
    expect((await screen.findAllByRole('row')).map((row) => row.textContent)).toEqual(['SpeakerAzimuth', 'S70']);
    expect(screen.getByRole('button', { name: 'Draft with 3 links' })).toBeTruthy();
  });

  it('counts a note locked since, without its title or text', async () => {
    notes.set('method', collectableNote('method', 'Response method', { pin_locked: true }));
    await openPanel();
    expect(screen.getByText(/^1 collected note left out/)).toBeTruthy();
    expect(screen.queryByText(/Response method/)).toBeNull();
    expect(screen.getByRole('button', { name: 'Draft with 2 links' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Remove it' }));
    expect(useCollectedNotesStore.getState().entries).toHaveLength(2);
  });

  it('reorders and removes without reading the notes again, and opens a passage where it is', async () => {
    await openPanel();
    const readsOnOpen = api.getNote.mock.calls.length;
    fireEvent.click(screen.getByRole('button', { name: 'Move “Arc geometry” up' }));
    fireEvent.click(screen.getByRole('button', { name: 'Remove “Response method” from the list' }));
    expect(listedTitles()).toEqual(['Arc geometry', 'Journal › Trial 17']);
    expect(api.getNote).toHaveBeenCalledTimes(readsOnOpen);

    fireEvent.click(screen.getByRole('button', { name: 'Open “Journal › Trial 17”' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(useStore.getState()).toMatchObject({
      editingNoteId: 'journal', editorPassageLandingRequest: { landing: { quote: collectedPassage().quote, findPattern: 'bias' } },
    });
  });

  it('leaving from the peek closes the panel, closing the peek does not', async () => {
    await openPanel();
    fireEvent.click(screen.getByRole('button', { name: 'Peek at “Response method”' }));
    const peek = await screen.findByRole('dialog', { name: 'Response method' });
    fireEvent.click(within(peek).getByRole('button', { name: 'Close' }));
    expect(useCollectedNotesStore.getState().panelOpen).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Peek at “Response method”' }));
    fireEvent.click(within(await screen.findByRole('dialog', { name: 'Response method' })).getByRole('button', { name: 'Open' }));
    expect(useCollectedNotesStore.getState().panelOpen).toBe(false);
  });

  it('keeps the panel, list and question when the draft cannot be written', async () => {
    api.createNote.mockRejectedValue('disk full');
    await openPanel();
    fireEvent.change(screen.getByRole('textbox', { name: /^Question/ }), { target: { value: 'Why?' } });
    fireEvent.click(screen.getByRole('button', { name: 'Draft with 3 links' }));
    await waitFor(() => expect(screen.getByText(/disk full/)).toBeTruthy());
    expect(useCollectedNotesStore.getState()).toMatchObject({ question: 'Why?', panelOpen: true });
    expect(screen.getByRole('button', { name: 'Draft with 3 links' })).toBeTruthy();
  });

  it('holds the list and question still while the draft is written', async () => {
    let failWrite: (reason: string) => void = () => {};
    api.createNote.mockReturnValue(new Promise((_resolve, reject) => { failWrite = reject; }));
    await openPanel();
    const listControls = () => [
      screen.getByRole('textbox', { name: /^Question/ }),
      ...screen.getAllByRole('button', { name: /^(Remove|Move) “/ }),
    ] as (HTMLInputElement | HTMLButtonElement)[];
    expect(listControls().map((control) => control.disabled)).not.toContain(true);
    fireEvent.click(screen.getByRole('button', { name: 'Draft with 3 links' }));
    expect(listControls()).toHaveLength(10);
    expect(listControls().map((control) => control.disabled)).not.toContain(false);
    await waitFor(() => expect(api.createNote).toHaveBeenCalled());
    await act(async () => failWrite('disk full'));
    expect(listControls().map((control) => control.disabled)).not.toContain(true);
  });

  it('shows no note while the categories cannot be read, and tries again', async () => {
    api.allCategories.mockRejectedValueOnce('locked file');
    render(<CollectedNotesPanelHost />);
    act(openCollectedNotesPanel);
    await screen.findByText(/locked file/);
    expect(screen.queryByText('Response method')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('Response method')).toBeTruthy();
  });
});
