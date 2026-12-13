import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { NoteDto } from '../types';
import { noteboxNoteFixture } from '../views/noteboxTestFixtures';
import { InsertCitationButton } from './InsertCitationButton';

const CHEN = { source_id: '01jf3k6w0000000000000000cd', title: 'Chen et al.', kind: 'pdf', page_start: 12, page_end: 13 };

afterEach(() => {
  cleanup();
});

function sourceNote(overrides: Partial<NoteDto> = {}): NoteDto {
  return { ...noteboxNoteFixture({ id: 'chen-1', title: 'Chen on angles', source: CHEN }), ...overrides };
}

describe('InsertCitationButton', () => {
  it('inserts the source title and pages as the link text', () => {
    const onInsertCitation = vi.fn();
    render(<InsertCitationButton loadedNote={sourceNote()} onInsertCitation={onInsertCitation} />);
    fireEvent.click(screen.getByRole('button', { name: 'Insert citation' }));
    expect(onInsertCitation).toHaveBeenCalledWith('Chen et al., pp. 12–13');
  });

  it('is absent while loading, for own notes and for a PIN-locked source note', () => {
    const { rerender } = render(<InsertCitationButton loadedNote={null} onInsertCitation={vi.fn()} />);
    expect(screen.queryByRole('button')).toBeNull();
    rerender(<InsertCitationButton loadedNote={noteboxNoteFixture({ id: 'mine', title: 'Mine' })} onInsertCitation={vi.fn()} />);
    expect(screen.queryByRole('button')).toBeNull();
    rerender(<InsertCitationButton loadedNote={sourceNote({ pin_locked: true })} onInsertCitation={vi.fn()} />);
    expect(screen.queryByRole('button')).toBeNull();
  });
});
