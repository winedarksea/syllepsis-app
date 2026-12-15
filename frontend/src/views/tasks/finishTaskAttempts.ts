// "Finish and create follow-up" writes two notes, the follow-up first. If the second write fails,
// the follow-up exists while the task is still open, so the attempt is kept here, per book and
// task, until the finish succeeds: whichever control the writer uses next resumes it with the same
// follow-up id and the same items (core refuses other counts) instead of creating a second one.
//
// In memory only: after an app restart an unfinished attempt is forgotten, and finishing the task
// again creates a new follow-up beside the first.

import { api } from '../../lib/api';
import { noteIdentity } from '../../lib/noteDescendants';
import { ulidTail } from '../../lib/noteLinks';
import { useStore } from '../../lib/store';
import type { FinishTaskWithFollowUpRequest } from '../../types';

export interface FinishTaskAttempt {
  request: FinishTaskWithFollowUpRequest;
  /** Resolves when the last send got its answer and the attempt was updated or forgotten. */
  settled: Promise<void>;
  /** Both notes are written: nothing to resume. */
  finished: boolean;
}

/** What is on disk under an attempt's follow-up id. */
export type AttemptedFollowUp =
  | { state: 'saved'; noteId: string; pinLocked: boolean }
  /** Never written, or the writer trashed, merged or deleted it since: a new one may be made. */
  | { state: 'absent' }
  /** Could not be checked, so it has to be assumed saved. */
  | { state: 'unknown' };

const attemptsByTask = new Map<string, FinishTaskAttempt>();

const openBookPath = () => useStore.getState().book?.path ?? null;

function attemptKey(taskId: string): string {
  return JSON.stringify([openBookPath(), noteIdentity(taskId)]);
}

export function unfinishedAttemptFor(taskId: string): FinishTaskAttempt | null {
  return attemptsByTask.get(attemptKey(taskId)) ?? null;
}

export function forgetAttempt(attempt: FinishTaskAttempt) {
  for (const [key, kept] of attemptsByTask) if (kept === attempt) attemptsByTask.delete(key);
}

/** Looks the follow-up up by the id the client minted for it. */
export async function findAttemptedFollowUp(request: FinishTaskWithFollowUpRequest): Promise<AttemptedFollowUp> {
  const bookPath = openBookPath();
  try {
    const resolvedId = await api.resolveNoteLink(`note-${request.follow_up_ulid}`);
    const note = resolvedId === null ? null : await api.getNote(resolvedId);
    // Another book opened meanwhile: the answer is about that one.
    if (openBookPath() !== bookPath) return { state: 'unknown' };
    const mergedAway = note !== null && ulidTail(note.id).toLowerCase() !== request.follow_up_ulid.toLowerCase();
    if (note === null || mergedAway || note.metadata.lifecycle?.marked_for_deletion_at) return { state: 'absent' };
    return { state: 'saved', noteId: note.id, pinLocked: note.pin_locked === true };
  } catch (error) {
    console.warn('Finish with follow-up: could not check for a saved follow-up', error);
    return { state: 'unknown' };
  }
}

export class UnfinishedFollowUpError extends Error {
  readonly followUp: AttemptedFollowUp;

  constructor(cause: unknown, followUp: AttemptedFollowUp) {
    super(cause instanceof Error ? cause.message : String(cause));
    this.followUp = followUp;
  }
}

/** Sends the request and keeps it as this task's attempt unless the finish succeeds or nothing was
 * written. Throws `UnfinishedFollowUpError`, saying which. */
export async function sendFinishAttempt<Outcome>(
  request: FinishTaskWithFollowUpRequest,
  write: () => Promise<Outcome>,
): Promise<Outcome> {
  let settle: () => void = () => {};
  const attempt: FinishTaskAttempt = {
    request, finished: false, settled: new Promise((resolve) => { settle = resolve; }),
  };
  // Kept before sending: the view (and its dialog) can go away before the answer arrives.
  attemptsByTask.set(attemptKey(request.original_id), attempt);
  try {
    const outcome = await write();
    attempt.finished = true;
    forgetAttempt(attempt);
    return outcome;
  } catch (error) {
    const followUp = await findAttemptedFollowUp(request);
    if (followUp.state === 'absent') forgetAttempt(attempt);
    throw new UnfinishedFollowUpError(error, followUp);
  } finally {
    settle();
  }
}

/** Tests only. */
export function forgetAllAttemptsForTests() {
  attemptsByTask.clear();
}
