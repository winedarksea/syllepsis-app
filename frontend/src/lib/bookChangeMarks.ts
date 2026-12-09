// "Has anything changed since?" for data the frontend holds across an editor visit (the last list
// view, the sidebar). Marks are taken when the data is held and compared when it would be shown
// again: equal marks mean nothing that could change it happened, so the refetch (a whole-book
// scan, seconds on a low-end phone) is skipped. Any doubt counts as a change.

import { currentPossibleWriteRevision } from './ipcWriteRevision';
import { useBookOrderStore } from './bookOrderStore';
import { usePinLockStore } from './pinLock';

export interface BookChangeMarks {
  /** Commands that may write: saves, creates, lock changes, applied proposals, … */
  possibleWriteRevision: number;
  /** Structure changes, including external file changes (see bookOrderStore). */
  structureRevision: number;
  /** PIN unlock state: locked notes show placeholders until unlocked. */
  pinUnlocked: boolean;
}

export function currentBookChangeMarks(): BookChangeMarks {
  return {
    possibleWriteRevision: currentPossibleWriteRevision(),
    structureRevision: useBookOrderStore.getState().structureRevision,
    pinUnlocked: usePinLockStore.getState().status?.unlocked ?? false,
  };
}

export function bookChangedSince(marks: BookChangeMarks): boolean {
  const now = currentBookChangeMarks();
  return now.possibleWriteRevision !== marks.possibleWriteRevision
    || now.structureRevision !== marks.structureRevision
    || now.pinUnlocked !== marks.pinUnlocked;
}

/** Wait before a deferred revalidation, so a quick tap on another note cancels it first. */
export const DEFERRED_REVALIDATION_DELAY_MS = 600;
/** Upper bound on the idle wait after that delay. */
export const DEFERRED_REVALIDATION_IDLE_TIMEOUT_MS = 2000;

/** Runs `task` after the delay and the next idle period; the returned function cancels it. */
export function runDeferredRevalidation(task: () => void): () => void {
  let idleHandle: number | null = null;
  let cancelled = false;
  const timer = setTimeout(() => {
    if (cancelled) return;
    if (typeof window.requestIdleCallback === 'function') {
      idleHandle = window.requestIdleCallback(() => { if (!cancelled) task(); }, {
        timeout: DEFERRED_REVALIDATION_IDLE_TIMEOUT_MS,
      });
    } else {
      task();
    }
  }, DEFERRED_REVALIDATION_DELAY_MS);
  return () => {
    cancelled = true;
    clearTimeout(timer);
    if (idleHandle !== null && typeof window.cancelIdleCallback === 'function') window.cancelIdleCallback(idleHandle);
  };
}
