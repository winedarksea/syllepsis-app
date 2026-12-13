// Serializes note saves: at most one persist runs at a time, and any save requested while one is
// in flight is coalesced into a single trailing save that runs as soon as the current one settles.
// Dropping that request (the old behavior) lost every keystroke typed during a slow save.
//
// Contract:
// - `save()` resolves true only once content at least as new as the moment of the call is on disk,
//   so callers (Back, Merge, Split, note switching) can safely await it and abort on false.
// - The note is marked clean only when no edit landed between the content snapshot and the
//   persist finishing; otherwise it stays dirty so autosave/Back/unmount still flush the newer text.
// - `runExclusive(work)` waits for the running persist, then holds the queue while `work` runs:
//   saves requested meanwhile coalesce into one trailing save that starts on release and so
//   carries the draft as `work` left it (a placement's new `prior` cannot be overtaken by a save
//   snapshotted before it). Exclusive runs are themselves serialized.

import { useRef } from 'react';

// Saves still running or queued across every saver. An editor's unmount flush keeps running after
// the editor is gone, so callers that swap the backend's book (which would make that save fail
// against the wrong book) must wait on this module-level set rather than on any one editor.
const pendingNoteSaves = new Set<Promise<boolean>>();

function trackPendingNoteSave(save: Promise<boolean>): Promise<boolean> {
  if (pendingNoteSaves.has(save)) return save;
  pendingNoteSaves.add(save);
  void save.finally(() => pendingNoteSaves.delete(save));
  return save;
}

/** Resolves once no note save is running or queued in any editor (saves requested while waiting
 * are waited on too). True only when every awaited save persisted; false means some edit did not
 * reach disk (its editor's own failure path recorded it), so the caller should not switch books. */
export async function awaitAllPendingNoteSaves(): Promise<boolean> {
  let everySavePersisted = true;
  while (pendingNoteSaves.size > 0) {
    const results = await Promise.all([...pendingNoteSaves]);
    if (results.includes(false)) everySavePersisted = false;
  }
  return everySavePersisted;
}

export interface SerializedSaveDependencies {
  /** Captures the current content synchronously before its first await, then persists it.
   *  Returns false (never throws) when the content was not written. */
  persistLatestContent: () => Promise<boolean>;
  /** Monotonic counter bumped synchronously on every user edit. */
  readEditRevision: () => number;
  /** Called after a successful persist with no edits since its snapshot. */
  markClean: () => void;
  /** Shows an exception `persistLatestContent` threw despite its contract, so a failed save is
   *  never silent (e.g. a parser bug before the persist's own try block). */
  reportUnexpectedError: (error: unknown) => void;
}

export interface SerializedSaver {
  save: () => Promise<boolean>;
  runExclusive: <Result>(work: () => Promise<Result>) => Promise<Result>;
}

export function createSerializedSaver(dependencies: SerializedSaveDependencies): SerializedSaver {
  let runningSave: Promise<boolean> | null = null;
  let trailingSaveRequest: { promise: Promise<boolean>; resolve: (persisted: boolean) => void } | null = null;
  // True while an exclusive run holds the queue: no persist may start until it releases.
  let queueHeld = false;
  let exclusiveRunsSettled: Promise<void> = Promise.resolve();

  const persistOnce = async (): Promise<boolean> => {
    // Snapshot before persist starts: persist captures content synchronously on entry, so any
    // revision bump after this point is an edit the write did not include.
    const editRevisionAtSnapshot = dependencies.readEditRevision();
    let persisted: boolean;
    try {
      persisted = await dependencies.persistLatestContent();
    } catch (error) {
      dependencies.reportUnexpectedError(error);
      persisted = false;
    }
    if (persisted && dependencies.readEditRevision() === editRevisionAtSnapshot) dependencies.markClean();
    return persisted;
  };

  const startTrailingSaveIfRequested = (): boolean => {
    const request = trailingSaveRequest;
    if (!request) return false;
    trailingSaveRequest = null;
    void startSave().then(request.resolve);
    return true;
  };

  const startSave = (): Promise<boolean> => {
    const save = persistOnce();
    runningSave = save;
    void save.then(() => {
      // Hand off to the trailing save synchronously so no new caller can slip in a concurrent run.
      // While the queue is held the trailing save waits for the release instead.
      if (queueHeld || !startTrailingSaveIfRequested()) runningSave = null;
    });
    return save;
  };

  const runExclusiveNow = async <Result>(work: () => Promise<Result>): Promise<Result> => {
    queueHeld = true;
    try {
      while (runningSave) await runningSave;
      return await work();
    } finally {
      queueHeld = false;
      if (!runningSave) startTrailingSaveIfRequested();
    }
  };

  return {
    save: () => {
      if (!runningSave && !queueHeld) return trackPendingNoteSave(startSave());
      if (!trailingSaveRequest) {
        let resolve!: (persisted: boolean) => void;
        const promise = new Promise<boolean>((onResolve) => { resolve = onResolve; });
        trailingSaveRequest = { promise, resolve };
      }
      return trackPendingNoteSave(trailingSaveRequest.promise);
    },
    runExclusive: <Result>(work: () => Promise<Result>): Promise<Result> => {
      const run = exclusiveRunsSettled.then(() => runExclusiveNow(work));
      exclusiveRunsSettled = run.then(() => undefined, () => undefined);
      // An exclusive run (e.g. a placement) writes too; its own caller reports its outcome.
      void trackPendingNoteSave(exclusiveRunsSettled.then(() => true));
      return run;
    },
  };
}

/** Component-lifetime saver; dependencies are read through a ref so the latest render's
 *  closures are used without recreating the queue (which would lose in-flight state). */
export function useSerializedSave(dependencies: SerializedSaveDependencies): SerializedSaver {
  const dependenciesRef = useRef(dependencies);
  dependenciesRef.current = dependencies;
  const saverRef = useRef<SerializedSaver | null>(null);
  if (!saverRef.current) {
    saverRef.current = createSerializedSaver({
      persistLatestContent: () => dependenciesRef.current.persistLatestContent(),
      readEditRevision: () => dependenciesRef.current.readEditRevision(),
      markClean: () => dependenciesRef.current.markClean(),
      reportUnexpectedError: (error) => dependenciesRef.current.reportUnexpectedError(error),
    });
  }
  return saverRef.current;
}
