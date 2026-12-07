import { describe, expect, it } from 'vitest';
import { descendantNoteIds } from './noteDescendants';
import type { NoteDto } from '../types';

const ULID_A = '01JAAAAAAAAAAAAAAAAAAAAAAA';
const ULID_B = '01JBBBBBBBBBBBBBBBBBBBBBBB';
const ULID_C = '01JCCCCCCCCCCCCCCCCCCCCCCC';

function noteFollowing(id: string, priorId?: string): NoteDto {
  return {
    id,
    prior: priorId ? { target: { note: priorId }, kind: 'new_paragraph' } : undefined,
  } as NoteDto;
}

describe('descendantNoteIds', () => {
  it('follows prior edges forward, matching a prior written under an older slug', () => {
    const notes = [
      noteFollowing(`note-root-${ULID_A}`),
      noteFollowing(`note-child-${ULID_B}`, `note-old-slug-${ULID_A}`),
      noteFollowing(`note-grandchild-${ULID_C}`, `note-child-${ULID_B}`),
    ];
    expect(descendantNoteIds(`note-root-${ULID_A}`, notes)).toEqual(
      new Set([`note-child-${ULID_B}`, `note-grandchild-${ULID_C}`]),
    );
    expect(descendantNoteIds(`note-grandchild-${ULID_C}`, notes)).toEqual(new Set());
  });
});
