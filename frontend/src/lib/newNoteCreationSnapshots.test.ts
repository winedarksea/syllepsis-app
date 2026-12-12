import { describe, expect, it } from 'vitest';
import {
  creationSnapshotOf, forgetAllCreationSnapshots, recordNewNoteCreationSnapshot, storedNoteIsUntouchedSinceCreation,
} from './newNoteCreationSnapshots';
import { unlockedNote } from '../editor/editorTestFixtures';
import type { NoteDto } from '../types';

const CREATED = unlockedNote({ id: 'note-new', title: '', summary: '', body: '' });

function withMetadata(note: NoteDto, metadata: Partial<NoteDto['metadata']>): NoteDto {
  return { ...note, metadata: { ...note.metadata, ...metadata } };
}

describe('storedNoteIsUntouchedSinceCreation', () => {
  it('accepts the note as created, even with the trailing newline core drops on read', () => {
    expect(storedNoteIsUntouchedSinceCreation({ ...CREATED, body: '\n' }, CREATED)).toBe(true);
  });

  it.each<[string, NoteDto]>([
    ['typed text', { ...CREATED, body: 'words' }],
    ['a title', { ...CREATED, title: 'Title' }],
    ['a category', { ...CREATED, categories: ['house'] }],
    ['a place in the book', { ...CREATED, prior: { target: { note: 'n-kitchen' }, kind: 'new_paragraph' }, sorted: true }],
    ['a location', { ...CREATED, location: 'Tokyo' }],
    ['an attachment', { ...CREATED, asset: { uuid: 'u', media_type: 'image/png', intrinsic_dimensions: [1, 1], original_filename: 'a.png' } }],
    ['a PIN lock', { ...CREATED, pin_locked: true }],
    ['a lifecycle lock', withMetadata(CREATED, { lifecycle: { lock: 'unlock_delay' } })],
    ['locked asset references', withMetadata(CREATED, { locked_asset_refs: ['asset'] })],
    ['a later update', withMetadata(CREATED, { dates: { ...CREATED.metadata.dates, updated: '2026-12-12T00:00:00Z' } })],
    ['a body preview', { ...CREATED, body_is_preview: true }],
    ['a mark for deletion', withMetadata(CREATED, { lifecycle: { marked_for_deletion_at: '2026-12-12T00:00:00Z' } })],
  ])('keeps a note with %s', (_change, stored) => {
    expect(storedNoteIsUntouchedSinceCreation(stored, CREATED)).toBe(false);
  });

  it('keeps a note whose update time cannot be read', () => {
    const unreadable = withMetadata(CREATED, { dates: { ...CREATED.metadata.dates, updated: 'not a date' } });
    expect(storedNoteIsUntouchedSinceCreation(unreadable, unreadable)).toBe(false);
  });
});

describe('creation snapshots', () => {
  it.each(['table', 'drawing', 'picture', 'commentary'] as const)('never records a %s, whose content is not all in the body', (type) => {
    forgetAllCreationSnapshots();
    const created = { ...CREATED, type };
    recordNewNoteCreationSnapshot(created);
    expect(creationSnapshotOf(created.id)).toBeNull();
    expect(storedNoteIsUntouchedSinceCreation(created, created)).toBe(false);
  });
});
