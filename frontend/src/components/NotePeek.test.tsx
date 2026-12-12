import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { unlockedNote } from '../editor/editorTestFixtures';
import { EMPTY_READING_TRAIL } from '../lib/readingTrail';
import { useStore } from '../lib/store';
import type { NoteDto } from '../types';
import { NotePeek } from './NotePeek';

const mocks = vi.hoisted(() => ({
  getNote: vi.fn<(id: string) => Promise<NoteDto>>(),
  renderNoteMarkdown: vi.fn(async ({ markdown }: { markdown?: string | null }) => `<p>${markdown ?? ''}</p>`),
}));

vi.mock('../lib/api', () => ({
  api: { getNote: mocks.getNote, renderNoteMarkdown: mocks.renderNoteMarkdown },
}));

const PEEKED = unlockedNote({ id: 'related-1', title: 'Compost guide', body: 'Turn the pile weekly.' });

describe('NotePeek', () => {
  beforeEach(() => {
    mocks.getNote.mockReset();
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

  it('explains a load failure instead of showing an empty note', async () => {
    mocks.getNote.mockRejectedValue(new Error('note not found'));
    render(<NotePeek noteId="related-1" fallbackTitle="Compost guide" onClose={() => {}} />);
    expect((await screen.findByRole('alert')).textContent).toContain('Could not load this note: note not found');
  });
});
