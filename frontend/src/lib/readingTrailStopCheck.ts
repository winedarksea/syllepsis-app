// Before Back reopens a note from the reading trail, check that the note is still there: it may
// have been merged away, moved to the trash or deleted while it sat on the trail. Reopening it
// would show a note the writer just got rid of (or a load error), so such stops are skipped, and a
// merged stop opens the note its text now lives in.

import type { NoteDto } from '../types';
import { api } from './api';
import type { ReadingTrail } from './readingTrail';

export interface TrailStopLookups {
  /** The id a link to `noteId` should open (following `merged_into`), or null when nothing exists. */
  resolveNoteLink: (noteId: string) => Promise<string | null>;
  getNote: (noteId: string) => Promise<NoteDto>;
}

const BACKEND_TRAIL_STOP_LOOKUPS: TrailStopLookups = {
  resolveNoteLink: (noteId) => api.resolveNoteLink(noteId),
  getNote: (noteId) => api.getNote(noteId),
};

/** The id Back should open for a trail stop, or null when the stop should be skipped. A lookup
 * that fails keeps the stop, so the editor reports the real problem instead of Back silently
 * passing a note that may still exist. */
async function openableTrailNoteId(noteId: string, lookups: TrailStopLookups): Promise<string | null> {
  let resolvedNoteId: string | null;
  try {
    resolvedNoteId = await lookups.resolveNoteLink(noteId);
  } catch (resolveError) {
    console.warn('Reading trail: resolve_note_link failed', resolveError);
    return noteId;
  }
  if (resolvedNoteId === null) return null;
  try {
    const resolvedNote = await lookups.getNote(resolvedNoteId);
    // In the trash: discarded, or the end of a merge chain whose target was itself trashed.
    return resolvedNote.metadata.lifecycle?.marked_for_deletion_at ? null : resolvedNoteId;
  } catch (readError) {
    console.warn('Reading trail: get_note failed', readError);
    return resolvedNoteId;
  }
}

/** The trail with the stop Back would reopen checked: stops whose note is gone are dropped (Back
 * then falls through to the next stop or the list), and a merged stop is pointed at its merge
 * target. Stops for the note still open are left for `trailAfterGoingBack` to skip. */
export async function trailWithNextStopChecked(
  trail: ReadingTrail,
  currentNoteId: string | null,
  lookups: TrailStopLookups = BACKEND_TRAIL_STOP_LOOKUPS,
): Promise<ReadingTrail> {
  const entries = [...trail.entries];
  for (let index = entries.length - 1; index >= 0; index -= 1) {
    const entry = entries[index];
    if (entry.kind === 'view') break;
    if (entry.noteId === currentNoteId) continue;
    const openableNoteId = await openableTrailNoteId(entry.noteId, lookups);
    // Merged into the note now open: going "back" to it would look like Back did nothing.
    if (openableNoteId === null || openableNoteId === currentNoteId) {
      entries.splice(index, 1);
      continue;
    }
    if (openableNoteId === entry.noteId) break;
    // The saved scroll belonged to the merged-away body, so the target opens at the top.
    entries[index] = { ...entry, noteId: openableNoteId, scrollOffsets: {} };
    break;
  }
  return entries.length === trail.entries.length && entries.every((entry, index) => entry === trail.entries[index])
    ? trail
    : { ...trail, entries };
}
