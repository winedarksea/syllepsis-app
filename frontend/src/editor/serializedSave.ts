// Serializes note saves: at most one persist runs at a time, and any save requested while one is
// in flight is coalesced into a single trailing save that runs as soon as the current one settles.
// Dropping that request (the old behavior) lost every keystroke typed during a slow save.
//
// Contract:
// - `save()` resolves true only once content at least as new as the moment of the call is on disk,
//   so callers (Back, Merge, Split, note switching) can safely await it and abort on false.
// - The note is marked clean only when no edit landed between the content snapshot and the
//   persist finishing; otherwise it stays dirty so autosave/Back/unmount still flush the newer text.

import { useRef } from 'react';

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
}

export function createSerializedSaver(dependencies: SerializedSaveDependencies): SerializedSaver {
  let runningSave: Promise<boolean> | null = null;
  let trailingSaveRequest: { promise: Promise<boolean>; resolve: (persisted: boolean) => void } | null = null;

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

  const startSave = (): Promise<boolean> => {
    const save = persistOnce();
    runningSave = save;
    void save.then(() => {
      // Hand off to the trailing save synchronously so no new caller can slip in a concurrent run.
      const request = trailingSaveRequest;
      if (request) {
        trailingSaveRequest = null;
        void startSave().then(request.resolve);
      } else {
        runningSave = null;
      }
    });
    return save;
  };

  return {
    save: () => {
      if (!runningSave) return startSave();
      if (!trailingSaveRequest) {
        let resolve!: (persisted: boolean) => void;
        const promise = new Promise<boolean>((onResolve) => { resolve = onResolve; });
        trailingSaveRequest = { promise, resolve };
      }
      return trailingSaveRequest.promise;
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
