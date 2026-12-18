import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { unlockedNote } from '../editor/editorTestFixtures';
import { EMPTY_READING_TRAIL } from '../lib/readingTrail';
import { useStore } from '../lib/store';
import type { NoteDto, TableData } from '../types';
import { passageLocationOf } from '../test/passageLocationFixture';
import { NotePeek } from './NotePeek';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  readTableData: vi.fn<(id: string) => Promise<TableData>>(),
  renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown?: string | null }) => `<p>${markdown ?? ''}</p>`),
}));

vi.mock('../lib/api', () => ({
  api: { getNote: mocks.getNote, readTableData: mocks.readTableData, renderNoteMarkdown: mocks.renderNoteMarkdown },
}));

const PEEKED = unlockedNote({ id: 'related-1', title: 'Compost guide', body: 'Turn the pile weekly.' });

describe('NotePeek', () => {
  beforeEach(() => {
    mocks.getNote.mockReset();
    mocks.readTableData.mockReset();
    Element.prototype.scrollIntoView = vi.fn();
    mocks.getNote.mockResolvedValue(PEEKED);
    useStore.setState({ view: 'editor', editingNoteId: 'journal', editingMode: 'read', readingTrail: EMPTY_READING_TRAIL });
  });

  afterEach(cleanup);

  it('shows the note read-only without leaving the current note', async () => {
    render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={() => {}} />);
    const dialog = await screen.findByRole('dialog', { name: 'Compost guide' });
    expect(await within(dialog).findByText('Turn the pile weekly.')).toBeTruthy();
    expect(within(dialog).queryByRole('textbox')).toBeNull();
    expect(useStore.getState().editingNoteId).toBe('journal');
  });

  it.each([['Open', 'read'], ['Edit', 'edit']] as const)('%s opens the note in %s mode on the reading trail', async (label, mode) => {
    const onClose = vi.fn();
    render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={onClose} />);
    fireEvent.click(await screen.findByRole('button', { name: label }));
    const state = useStore.getState();
    expect(onClose).toHaveBeenCalled();
    expect(state.editingNoteId).toBe('related-1');
    expect(state.editingMode).toBe(mode);
    expect(state.readingTrail.entries.at(-1)).toMatchObject({ kind: 'note', noteId: 'journal' });
  });

  it('does not show the body of a PIN-locked note', async () => {
    mocks.getNote.mockResolvedValue({ ...PEEKED, body: 'placeholder', pin_locked: true, unlocked: false });
    render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={() => {}} />);
    expect(await screen.findByText(/PIN-locked/)).toBeTruthy();
    expect(mocks.renderNoteMarkdown).not.toHaveBeenCalledWith({ markdown: 'placeholder' });
  });

  describe('opened on a passage', () => {
    const LANDING = { quote: 'Turn the pile again.', heading: null, excerpt: 'Turn the pile again.', findPattern: 'the pile', passageLocation: null };

    it('marks and scrolls to that passage, and Open lands there too', async () => {
      mocks.getNote.mockResolvedValue({ ...PEEKED, body: 'Wet the pile. Turn the pile again.' });
      render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={() => {}} passageLanding={LANDING} />);
      const activeMatch = await waitFor(() => {
        const mark = document.querySelector('.note-find-hit.active');
        expect(mark).not.toBeNull();
        return mark!;
      });
      expect(activeMatch.previousSibling?.textContent).toBe('. Turn ');
      expect(vi.mocked(Element.prototype.scrollIntoView).mock.contexts).toContain(activeMatch);
      fireEvent.click(screen.getByRole('button', { name: 'Open' }));
      expect(useStore.getState().editorPassageLandingRequest).toEqual({ noteId: 'related-1', landing: LANDING });
    });

    it('marks the whole passage from its body range, with the match inside it', async () => {
      const body = 'Wet the pile. Turn the pile again.';
      mocks.getNote.mockResolvedValue({ ...PEEKED, body });
      const landing = { ...LANDING, passageLocation: passageLocationOf(body, 'Turn the pile again.') };
      render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={() => {}} passageLanding={landing} />);
      const passageMark = await waitFor(() => {
        const mark = document.querySelector('mark.note-passage-landing');
        expect(mark).not.toBeNull();
        return mark!;
      });
      expect(passageMark.textContent).toBe('Turn the pile again.');
      expect(passageMark.querySelector('.note-find-hit.active')?.textContent).toBe('the pile');
      expect(screen.queryByText(/no longer in the note/)).toBeNull();
    });

    it('says so when the passage is gone', async () => {
      render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={() => {}} passageLanding={LANDING} />);
      expect(await screen.findByText(/no longer in the note/)).toBeTruthy();
      expect(document.querySelector('.note-find-hit')).toBeNull();
    });
  });

  it('shows a table note\'s header and first rows, marking the row that answers the search', async () => {
    mocks.getNote.mockResolvedValue({ ...PEEKED, type: 'table', body: '' });
    mocks.readTableData.mockResolvedValue({ rows: [['Speaker', 'Azimuth'], ['S1', '-90'], ['S7', '0']], csv_revision: 'r1' });
    render(<NotePeek noteId="related-1" fallbackTitle="Arc" onClose={() => {}} tableMatchQuery="S7" />);
    expect(await screen.findByRole('columnheader', { name: 'Azimuth' })).toBeTruthy();
    expect(screen.getByRole('cell', { name: 'S7' }).closest('tr')?.className).toBe('table-note-preview-match');
    expect(screen.getByRole('cell', { name: 'S1' }).closest('tr')?.className).toBe('');
  });

  it('never reads the cells of a PIN-locked table', async () => {
    mocks.getNote.mockResolvedValue({ ...PEEKED, type: 'table', body: '', pin_locked: true, unlocked: false });
    render(<NotePeek noteId="related-1" fallbackTitle="Arc" onClose={() => {}} />);
    expect(await screen.findByText(/PIN-locked/)).toBeTruthy();
    expect(mocks.readTableData).not.toHaveBeenCalled();
  });

  it('explains a load failure instead of showing an empty note', async () => {
    mocks.getNote.mockRejectedValue(new Error('note not found'));
    render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={() => {}} />);
    expect((await screen.findByRole('alert')).textContent).toContain('Could not load this note: note not found');
  });
});
