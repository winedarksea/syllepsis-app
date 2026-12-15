import { describe, expect, it } from 'vitest';
import { unlockedNote } from '../editor/editorTestFixtures';
import { describeNotePosition } from '../editor/notePositionSummary';
import type { NoteDto } from '../types';

const unplaced = (): NoteDto => ({ ...unlockedNote(), prior: null, sorted: false });
const referenceOnly = (note: NoteDto): NoteDto => ({
  ...note, metadata: { ...note.metadata, lifecycle: { ...note.metadata.lifecycle, reference_only: true } },
});

describe('what a note outside the book is called', () => {
  it('tells a reference-only note from one that still waits for a place', () => {
    expect(describeNotePosition(unplaced(), [], null)).toBe('Not in book');
    expect(describeNotePosition(referenceOnly(unplaced()), [], null)).toBe('Outside manuscript');
  });

  it('a placed note is in the book whatever flag it still carries', () => {
    const placed = referenceOnly({ ...unplaced(), prior: { target: { note: 'n-1' }, kind: 'new_paragraph' } as NoteDto['prior'], sorted: true });
    expect(describeNotePosition(placed, [], null)).toBe('In book');
  });
});
