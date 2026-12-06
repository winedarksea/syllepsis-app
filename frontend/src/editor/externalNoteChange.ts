// Whether the note on disk really differs from what the editor last knew to be stored. A
// book-wide watcher event (category/config edit, or a rescan after the OS dropped events) names no
// notes, so the editor checks its own note this way before pausing autosave behind the
// "changed outside the editor" banner: a false banner stops saves and risks the typed text.

import type { NoteDto } from '../types';
import { bodyAsStoredOnDisk } from './storedBody';

function storedContent(note: NoteDto) {
  return JSON.stringify([
    note.title,
    note.summary,
    bodyAsStoredOnDisk(note.body),
    note.categories,
  ]);
}

/** True only when `onDisk` matches none of `baselines` (e.g. the note as of the event and as of
 * the reply: a save landing in between must not look like an outside change). */
export function storedNoteDiffersFromBaselines(
  onDisk: NoteDto,
  baselines: Array<NoteDto | null>,
): boolean {
  const known = baselines.filter((note): note is NoteDto => note !== null);
  if (known.length === 0) return false;
  const onDiskContent = storedContent(onDisk);
  return known.every((baseline) => storedContent(baseline) !== onDiskContent);
}
