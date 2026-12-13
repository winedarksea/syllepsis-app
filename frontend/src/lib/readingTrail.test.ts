import { afterEach, describe, expect, it } from 'vitest';
import {
  EMPTY_READING_TRAIL, nextBackEntry, READING_TRAIL_MAX_ENTRIES, registerOpenNotePositionReader,
  trailAfterGoingBack, trailAfterOpeningNote, trailWithViewStopReplaced, type ReadingTrail,
  type ReadingTrailNoteEntry,
} from './readingTrail';

const trailNote = (noteId: string): ReadingTrailNoteEntry => ({
  kind: 'note', noteId, mode: 'read', title: noteId, scrollOffsets: {},
});

function editorState(readingTrail: ReadingTrail, editingNoteId: string | null) {
  return { readingTrail, view: 'editor' as const, editingNoteId, editingMode: 'edit' as const };
}

describe('trailAfterOpeningNote', () => {
  let unregister: () => void = () => {};
  afterEach(() => unregister());

  it('starts a new trail at the view a note is opened from', () => {
    const trail = trailAfterOpeningNote(
      { readingTrail: { entries: [trailNote('stale')], scrollToRestore: null }, view: 'graph', editingNoteId: null, editingMode: 'read' },
      'note-1',
    );
    expect(trail).toEqual({ entries: [{ kind: 'view', view: 'graph' }], scrollToRestore: null });
  });

  it('pushes the note being left with the mode, title and scroll its editor reports', () => {
    unregister = registerOpenNotePositionReader(() => ({
      noteId: 'journal', mode: 'read', title: 'Field journal', scrollOffsets: { '.editor-read-wrap': 1654 },
    }));
    const start: ReadingTrail = { entries: [{ kind: 'view', view: 'search' }], scrollToRestore: null };
    const trail = trailAfterOpeningNote(editorState(start, 'journal'), 'related');
    expect(trail.entries.at(-1)).toEqual({
      kind: 'note', noteId: 'journal', mode: 'read', title: 'Field journal', scrollOffsets: { '.editor-read-wrap': 1654 },
    });
  });

  it('falls back to the store mode when no editor reports the note being left', () => {
    unregister = registerOpenNotePositionReader(() => ({ noteId: 'other', mode: 'read', title: '', scrollOffsets: {} }));
    const trail = trailAfterOpeningNote(editorState(EMPTY_READING_TRAIL, 'journal'), 'related');
    expect(trail.entries).toEqual([{ kind: 'note', noteId: 'journal', mode: 'edit', title: '', scrollOffsets: {} }]);
  });

  it('leaves the trail alone for Previous/Next and for reopening the same note', () => {
    const start: ReadingTrail = { entries: [{ kind: 'view', view: 'book' }], scrollToRestore: null };
    expect(trailAfterOpeningNote(editorState(start, 'a'), 'b', true).entries).toEqual(start.entries);
    expect(trailAfterOpeningNote(editorState(start, 'a'), 'a').entries).toEqual(start.entries);
  });

  it(`keeps at most ${READING_TRAIL_MAX_ENTRIES} entries, dropping the oldest notes but not the list`, () => {
    let trail: ReadingTrail = { entries: [{ kind: 'view', view: 'search' }], scrollToRestore: null };
    let current = 'note-0';
    for (let step = 1; step <= READING_TRAIL_MAX_ENTRIES + 5; step += 1) {
      trail = trailAfterOpeningNote(editorState(trail, current), `note-${step}`);
      current = `note-${step}`;
    }
    expect(trail.entries).toHaveLength(READING_TRAIL_MAX_ENTRIES);
    expect(trail.entries[0]).toEqual({ kind: 'view', view: 'search' });
    expect(trail.entries.at(-1)).toMatchObject({ kind: 'note', noteId: `note-${READING_TRAIL_MAX_ENTRIES + 4}` });
  });
});

describe('trailAfterGoingBack', () => {
  it('reopens the previous note and asks for its scroll to be restored', () => {
    const journal = { ...trailNote('journal'), scrollOffsets: { '.editor-content': 300 } };
    const trail: ReadingTrail = { entries: [{ kind: 'view', view: 'search' }, journal], scrollToRestore: null };
    const { trail: after, destination } = trailAfterGoingBack(trail, 'related');
    expect(destination).toEqual({ kind: 'note', noteId: 'journal', mode: 'read' });
    expect(after.entries).toEqual([{ kind: 'view', view: 'search' }]);
    expect(after.scrollToRestore).toEqual({ noteId: 'journal', scrollOffsets: { '.editor-content': 300 } });
  });

  it('goes to the view the trail started from, or the Notebox when there is none', () => {
    const fromSearch: ReadingTrail = { entries: [{ kind: 'view', view: 'search' }], scrollToRestore: null };
    expect(trailAfterGoingBack(fromSearch, 'a')).toEqual({
      trail: EMPTY_READING_TRAIL, destination: { kind: 'view', view: 'search' },
    });
    expect(trailAfterGoingBack(EMPTY_READING_TRAIL, 'a').destination).toEqual({ kind: 'view', view: 'unsorted' });
  });

  it('skips stops for the note still open, so Back never looks like it did nothing', () => {
    const trail: ReadingTrail = {
      entries: [{ kind: 'view', view: 'book' }, trailNote('a'), trailNote('b'), trailNote('a')],
      scrollToRestore: null,
    };
    expect(trailAfterGoingBack(trail, 'a').destination).toEqual({ kind: 'note', noteId: 'b', mode: 'read' });
    expect(nextBackEntry(trail, 'a')).toEqual(trailNote('b'));
  });
});

describe('trailWithViewStopReplaced', () => {
  it('redirects only the matching view stop and returns the same trail when nothing matches', () => {
    const noteStop = trailNote('n1');
    const trail: ReadingTrail = { entries: [{ kind: 'view', view: 'category' }, noteStop], scrollToRestore: null };
    expect(trailWithViewStopReplaced(trail, 'category', 'unsorted').entries)
      .toEqual([{ kind: 'view', view: 'unsorted' }, noteStop]);
    expect(trailWithViewStopReplaced(trail, 'graph', 'unsorted')).toBe(trail);
  });
});
