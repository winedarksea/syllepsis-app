import { describe, expect, it } from 'vitest';
import { consumeOwnNoteUpdate, expectOwnNoteUpdate } from './ownNoteUpdates';
import { OWN_NOTE_UPDATE_EXPECTATION_MS } from './useSpacedNoteRefresh';

const NOTE_ID = 'note-sink-01JAAAAAAAAAAAAAAAAAAAAAAA';

describe('own note-updated events', () => {
  it('swallows exactly one expected event, and nothing once released or lapsed', () => {
    expectOwnNoteUpdate(NOTE_ID, 1_000);
    expect(consumeOwnNoteUpdate(NOTE_ID, 1_001)).toBe(true);
    expect(consumeOwnNoteUpdate(NOTE_ID, 1_002)).toBe(false);

    const release = expectOwnNoteUpdate(NOTE_ID, 2_000);
    release();
    expect(consumeOwnNoteUpdate(NOTE_ID, 2_001)).toBe(false);

    expectOwnNoteUpdate(NOTE_ID, 3_000);
    expect(consumeOwnNoteUpdate(NOTE_ID, 3_000 + OWN_NOTE_UPDATE_EXPECTATION_MS + 1)).toBe(false);
  });
});
