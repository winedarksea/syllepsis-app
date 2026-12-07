// `note-updated` events this window caused itself. A placement (insert_note_after) emits one for
// the moved note so other editors reload, but the editor that placed it already applied the new
// `prior`; treating its own event as an outside change would pause autosave or reload over the
// user's cursor and undo history. The caller registers the expectation before the command runs,
// because the event may arrive before the command's reply.

import { noteIdentity } from './noteDescendants';
import { OWN_NOTE_UPDATE_EXPECTATION_MS } from './useSpacedNoteRefresh';

/** Note identity → expiry times (ms) of the expected events, oldest first. */
const expectedUpdatesByNote = new Map<string, number[]>();

function liveExpiries(identity: string, nowMs: number): number[] {
  const live = (expectedUpdatesByNote.get(identity) ?? []).filter((expiry) => expiry > nowMs);
  if (live.length > 0) expectedUpdatesByNote.set(identity, live);
  else expectedUpdatesByNote.delete(identity);
  return live;
}

/** Expect one `note-updated` event for `noteId`. Call the returned function if the command
 * failed (no event will come). An expectation never met lapses, so it cannot swallow a later
 * genuine change. */
export function expectOwnNoteUpdate(noteId: string, nowMs = Date.now()): () => void {
  const identity = noteIdentity(noteId);
  const expiry = nowMs + OWN_NOTE_UPDATE_EXPECTATION_MS;
  expectedUpdatesByNote.set(identity, [...liveExpiries(identity, nowMs), expiry]);
  return () => {
    const remaining = (expectedUpdatesByNote.get(identity) ?? []);
    const index = remaining.indexOf(expiry);
    if (index >= 0) remaining.splice(index, 1);
    if (remaining.length === 0) expectedUpdatesByNote.delete(identity);
  };
}

/** True (and the expectation is used up) when this event for `noteId` was caused here. */
export function consumeOwnNoteUpdate(noteId: string, nowMs = Date.now()): boolean {
  const identity = noteIdentity(noteId);
  const live = liveExpiries(identity, nowMs);
  if (live.length === 0) return false;
  live.shift();
  if (live.length === 0) expectedUpdatesByNote.delete(identity);
  return true;
}
