// The reading trail: where the editor's Back goes. Following a note from inside another note
// (a related card, a link, the peek's Open) pushes the note being left, so Back returns to it in
// the same mode and scroll, and only then to the list the trail started from. Previous/Next keep
// the trail as it is: they walk a list rather than follow a reference. Pure functions; store.ts
// holds the state and the editor registers the live position reader.

import type { NoteScreenMode } from '../types';
import type { View } from './store';

/** Notes kept for Back. Short on purpose: a deep trail is a maze, and older stops are rarely wanted. */
export const READING_TRAIL_MAX_ENTRIES = 10;

/** Matches the old single return slot: with nothing recorded, Back goes to the Notebox. */
export const READING_TRAIL_DEFAULT_RETURN_VIEW: View = 'unsorted';

/** Scroll offset per scroller in the editor, keyed by the scroller's selector. */
export type ReadingTrailScrollOffsets = Readonly<Record<string, number>>;

export interface ReadingTrailViewEntry {
  kind: 'view';
  view: View;
}

export interface ReadingTrailNoteEntry {
  kind: 'note';
  noteId: string;
  mode: NoteScreenMode;
  /** The title as shown when the note was left, for "Back to “…”". */
  title: string;
  scrollOffsets: ReadingTrailScrollOffsets;
}

export type ReadingTrailEntry = ReadingTrailViewEntry | ReadingTrailNoteEntry;

export interface ReadingTrailScrollRestore {
  noteId: string;
  scrollOffsets: ReadingTrailScrollOffsets;
}

export interface ReadingTrail {
  /** Oldest first; Back pops the last one. */
  entries: readonly ReadingTrailEntry[];
  /** Set when Back reopens a trail note; the editor for that note applies it once and clears it. */
  scrollToRestore: ReadingTrailScrollRestore | null;
}

export const EMPTY_READING_TRAIL: ReadingTrail = { entries: [], scrollToRestore: null };

/** What the open editor reports about the note it shows, read at the moment the writer leaves it. */
export interface OpenNotePosition {
  noteId: string;
  mode: NoteScreenMode;
  title: string;
  scrollOffsets: ReadingTrailScrollOffsets;
}

type OpenNotePositionReader = () => OpenNotePosition;

// Module state rather than store state: the position changes on every scroll and keystroke, and
// only matters at the instant another note opens.
let openNotePositionReader: OpenNotePositionReader | null = null;

/** The editor registers while mounted. Returns the unregister function; it only removes its own reader. */
export function registerOpenNotePositionReader(reader: OpenNotePositionReader): () => void {
  openNotePositionReader = reader;
  return () => {
    if (openNotePositionReader === reader) openNotePositionReader = null;
  };
}

/** The live position of `noteId`, or null when no editor for that note is mounted. */
export function readOpenNotePosition(noteId: string): OpenNotePosition | null {
  const position = openNotePositionReader?.() ?? null;
  return position?.noteId === noteId ? position : null;
}

/** The store fields the trail reads when a note opens. */
export interface EditorStateWhenOpening {
  readingTrail: ReadingTrail;
  view: View;
  editingNoteId: string | null;
  /** Used when the editor did not report a position (it had not mounted yet). */
  editingMode: NoteScreenMode;
}

/** Keeps the first entry (the list the trail started from) and drops the oldest notes after it. */
function capEntries(entries: ReadingTrailEntry[]): ReadingTrailEntry[] {
  if (entries.length <= READING_TRAIL_MAX_ENTRIES) return entries;
  const overflow = entries.length - READING_TRAIL_MAX_ENTRIES;
  const firstKept = entries[0].kind === 'view' ? 1 : 0;
  return [...entries.slice(0, firstKept), ...entries.slice(firstKept + overflow)];
}

/** `keepReadingTrail` (Previous/Next): the new note takes the current note's place instead of
 * stacking on it. Opening from any view other than the editor starts a new trail at that view. */
export function trailAfterOpeningNote(
  state: EditorStateWhenOpening, openingNoteId: string, keepReadingTrail = false,
): ReadingTrail {
  const { readingTrail: trail, view: currentView, editingNoteId: currentNoteId } = state;
  if (currentView !== 'editor') {
    return { entries: [{ kind: 'view', view: currentView }], scrollToRestore: null };
  }
  if (keepReadingTrail || currentNoteId === null || currentNoteId === openingNoteId) {
    return { entries: trail.entries, scrollToRestore: null };
  }
  const position = readOpenNotePosition(currentNoteId);
  const leftNote: ReadingTrailNoteEntry = {
    kind: 'note',
    noteId: currentNoteId,
    mode: position?.mode ?? state.editingMode,
    title: position?.title ?? '',
    scrollOffsets: position?.scrollOffsets ?? {},
  };
  return { entries: capEntries([...trail.entries, leftNote]), scrollToRestore: null };
}

export type BackDestination =
  | { kind: 'view'; view: View }
  | { kind: 'note'; noteId: string; mode: NoteScreenMode };

export interface TrailAfterGoingBack {
  trail: ReadingTrail;
  destination: BackDestination;
}

/** Pops the trail. Stops for the note still open are skipped: after a delete, or a loop back to a
 * note already on the trail, returning to the same note would look like Back did nothing. */
export function trailAfterGoingBack(trail: ReadingTrail, currentNoteId: string | null): TrailAfterGoingBack {
  const remaining = [...trail.entries];
  let entry = remaining.pop();
  while (entry?.kind === 'note' && entry.noteId === currentNoteId) entry = remaining.pop();
  if (!entry || entry.kind === 'view') {
    return {
      trail: EMPTY_READING_TRAIL,
      destination: { kind: 'view', view: entry?.view ?? READING_TRAIL_DEFAULT_RETURN_VIEW },
    };
  }
  return {
    trail: { entries: remaining, scrollToRestore: { noteId: entry.noteId, scrollOffsets: entry.scrollOffsets } },
    destination: { kind: 'note', noteId: entry.noteId, mode: entry.mode },
  };
}

/** The entry Back would go to from `currentNoteId`, for the Back button's label. */
export function nextBackEntry(trail: ReadingTrail, currentNoteId: string | null): ReadingTrailEntry | null {
  for (let index = trail.entries.length - 1; index >= 0; index -= 1) {
    const entry = trail.entries[index];
    if (entry.kind === 'view' || entry.noteId !== currentNoteId) return entry;
  }
  return null;
}

/** The trail with every stop at `replacedView` sent to `replacementView` instead, for a view that
 * can no longer be shown (a reopened book's remembered category that turned out to be gone). The
 * same trail object comes back when nothing changes. */
export function trailWithViewStopReplaced(trail: ReadingTrail, replacedView: View, replacementView: View): ReadingTrail {
  if (!trail.entries.some((entry) => entry.kind === 'view' && entry.view === replacedView)) return trail;
  return {
    ...trail,
    entries: trail.entries.map((entry) => (
      entry.kind === 'view' && entry.view === replacedView ? { kind: 'view', view: replacementView } : entry
    )),
  };
}
