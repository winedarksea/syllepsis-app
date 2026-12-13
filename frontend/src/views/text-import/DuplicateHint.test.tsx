import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import type { ImportDuplicateMatch, NoteDto } from '../../types';
import { DuplicateHint } from './DuplicateHint';

vi.mock('../../lib/api', () => ({ api: { getNote: vi.fn(), renderNoteMarkdown: vi.fn() } }));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

const match = (noteId: string, title: string): ImportDuplicateMatch => ({
  note_id: noteId, title, lexical_containment: 0.9, semantic_similarity: null,
});

describe('DuplicateHint', () => {
  it('tells a note this import already saved apart from one already in the book, and peeks it labelled so', async () => {
    vi.mocked(api.getNote).mockResolvedValue({ id: 'saved-alpha', type: 'note', title: 'Alpha', body: 'Alpha body' } as NoteDto);
    vi.mocked(api.renderNoteMarkdown).mockResolvedValue('<p>Alpha body</p>');
    render(
      <DuplicateHint
        matches={[match('saved-alpha', 'Alpha'), match('older', 'Older note')]}
        savedNoteIdsThisImport={new Set(['saved-alpha'])}
        accepted
        onUntick={vi.fn()}
      />,
    );

    expect(screen.getByText('Possible repeat · In this import:', { exact: false })).toBeTruthy();
    expect(screen.getByText('Possible repeat · Already in the book:', { exact: false })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Alpha' }));
    const peek = await screen.findByRole('dialog');
    expect(peek.querySelector('.note-peek-context')?.textContent).toBe('In this import');
  });
});
