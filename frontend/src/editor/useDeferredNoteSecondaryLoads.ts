// Secondary editor loads (commentary count, sync activity, own notes on an excerpt, related notes, overlap, backlinks) wait until the
// note body is on screen, then run one at a time. Each of them reads book-wide data and takes the
// backend's book lock; fired together on mount they queued the body read behind them, which made
// switching notes take seconds on a low-end phone with a big book.

import { useEffect, useState } from 'react';

/** Gap after the body's first paint before secondary loads start, so a quick Prev/Next skips them. */
export const SECONDARY_LOAD_DELAY_AFTER_BODY_PAINT_MS = 150;

/** Lower runs first among loads waiting at the same time. */
export const SECONDARY_LOAD_PRIORITY = {
  bookOrder: 0,
  commentaryCount: 1,
  syncActivity: 2,
  ownNotesOnExcerpt: 3,
  relatedNotes: 4,
  overlapCandidates: 5,
  noteBacklinks: 6,
} as const;

export type CancelSecondaryLoad = () => void;

export interface SecondaryLoadQueue {
  /** Queues `load`; the returned function drops it if it has not started yet. */
  enqueue: (priority: number, load: () => Promise<unknown>) => CancelSecondaryLoad;
}

interface QueuedSecondaryLoad {
  priority: number;
  sequence: number;
  load: () => Promise<unknown>;
}

export interface ClosableSecondaryLoadQueue extends SecondaryLoadQueue {
  /** Drops every load that has not started and refuses new ones (the note was left). */
  close: () => void;
}

export function createSecondaryLoadQueue(): ClosableSecondaryLoadQueue {
  let pending: QueuedSecondaryLoad[] = [];
  let nextSequence = 0;
  let running = false;
  let drainScheduled = false;
  let closed = false;

  const takeNext = (): QueuedSecondaryLoad | undefined => {
    if (pending.length === 0) return undefined;
    let best = 0;
    for (let index = 1; index < pending.length; index += 1) {
      const candidate = pending[index];
      const current = pending[best];
      if (candidate.priority < current.priority
        || (candidate.priority === current.priority && candidate.sequence < current.sequence)) {
        best = index;
      }
    }
    return pending.splice(best, 1)[0];
  };

  const runNext = () => {
    drainScheduled = false;
    if (running || closed) return;
    const next = takeNext();
    if (!next) return;
    running = true;
    // Callers handle their own errors; a rejection here must not stall the queue.
    void next.load().catch(() => {}).finally(() => {
      running = false;
      runNext();
    });
  };

  // Started on a microtask so loads queued in the same commit (child effects run before the
  // parent's) are all present and run in priority order, not mount order.
  const scheduleDrain = () => {
    if (drainScheduled || running) return;
    drainScheduled = true;
    queueMicrotask(runNext);
  };

  return {
    enqueue: (priority, load) => {
      if (closed) return () => {};
      const queued = { priority, sequence: nextSequence++, load };
      pending.push(queued);
      scheduleDrain();
      return () => { pending = pending.filter((entry) => entry !== queued); };
    },
    close: () => {
      closed = true;
      pending = [];
    },
  };
}

/** Runs `load` through `queue`, or at once when the caller has no queue (`undefined`). */
export function runNowOrQueued(
  queue: SecondaryLoadQueue | undefined,
  priority: number,
  load: () => Promise<unknown>,
): CancelSecondaryLoad {
  if (queue) return queue.enqueue(priority, load);
  void load().catch(() => {});
  return () => {};
}

/**
 * The queue for this note's secondary loads: `null` until `bodyVisible` has been true for one
 * frame plus [`SECONDARY_LOAD_DELAY_AFTER_BODY_PAINT_MS`], closed when the note changes or the
 * editor unmounts so no load runs for a note that is no longer shown.
 */
export function useDeferredNoteSecondaryLoads(noteId: string, bodyVisible: boolean): SecondaryLoadQueue | null {
  const [queue, setQueue] = useState<ClosableSecondaryLoadQueue | null>(null);

  useEffect(() => {
    if (!bodyVisible) return;
    let createdQueue: ClosableSecondaryLoadQueue | null = null;
    let delayTimer: ReturnType<typeof setTimeout> | null = null;
    const frame = requestAnimationFrame(() => {
      delayTimer = setTimeout(() => {
        createdQueue = createSecondaryLoadQueue();
        setQueue(createdQueue);
      }, SECONDARY_LOAD_DELAY_AFTER_BODY_PAINT_MS);
    });
    return () => {
      cancelAnimationFrame(frame);
      if (delayTimer !== null) clearTimeout(delayTimer);
      createdQueue?.close();
      setQueue(null);
    };
  }, [bodyVisible, noteId]);

  return queue;
}
