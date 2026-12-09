// Following a note's `prior` chain forward, client-side.

import type { NoteDto } from '../types';

/** The fields the prior-chain walk reads; full notes and title entries both qualify. */
type NoteWithPrior = Pick<NoteDto, 'id' | 'prior'>;

/** Note ids end in a 26-character ulid; a `prior` may name a note under an older slug. */
const ULID_LENGTH = 26;
export const noteIdentity = (noteId: string) => noteId.slice(-ULID_LENGTH).toLowerCase();

/** Ids of the notes that follow `noteId` through `prior` edges, among `notes`. Placing the note
 * after one of them would make the order loop (the server refuses it), so they are not offered. */
export function descendantNoteIds(noteId: string, notes: NoteWithPrior[]): Set<string> {
  const successorsByPriorIdentity = new Map<string, NoteWithPrior[]>();
  for (const candidate of notes) {
    const target = candidate.prior?.target;
    if (!target || !('note' in target)) continue;
    const priorIdentity = noteIdentity(target.note);
    const successors = successorsByPriorIdentity.get(priorIdentity) ?? [];
    successors.push(candidate);
    successorsByPriorIdentity.set(priorIdentity, successors);
  }
  const rootIdentity = noteIdentity(noteId);
  const reachedIdentities = new Set<string>([rootIdentity]);
  const descendants = new Set<string>();
  const pending = [rootIdentity];
  while (pending.length > 0) {
    for (const successor of successorsByPriorIdentity.get(pending.pop()!) ?? []) {
      const successorIdentity = noteIdentity(successor.id);
      if (reachedIdentities.has(successorIdentity)) continue;
      reachedIdentities.add(successorIdentity);
      descendants.add(successor.id);
      pending.push(successorIdentity);
    }
  }
  return descendants;
}
