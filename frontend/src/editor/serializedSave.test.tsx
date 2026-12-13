import { describe, expect, it, vi } from 'vitest';
import { createSerializedSaver } from './serializedSave';
import { deferred } from './editorTestFixtures';

function saverHarness(createSaver: typeof createSerializedSaver = createSerializedSaver) {
  const pendingPersists: Array<ReturnType<typeof deferred<boolean>>> = [];
  let editRevision = 0;
  const markClean = vi.fn();
  const reportUnexpectedError = vi.fn();
  const persistLatestContent = vi.fn(() => {
    const pending = deferred<boolean>();
    pendingPersists.push(pending);
    return pending.promise;
  });
  const saver = createSaver({
    persistLatestContent,
    readEditRevision: () => editRevision,
    markClean,
    reportUnexpectedError,
  });
  return {
    saver,
    persistLatestContent,
    markClean,
    reportUnexpectedError,
    pendingPersists,
    edit: () => { editRevision += 1; },
  };
}

const flushMicrotasks = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('createSerializedSaver', () => {
  it('coalesces saves requested during an in-flight save into one trailing save', async () => {
    const harness = saverHarness();
    const firstSave = harness.saver.save();
    const trailingA = harness.saver.save();
    const trailingB = harness.saver.save();
    expect(trailingA).toBe(trailingB);
    expect(harness.persistLatestContent).toHaveBeenCalledTimes(1);

    harness.pendingPersists[0].resolve(true);
    await expect(firstSave).resolves.toBe(true);
    await flushMicrotasks();
    expect(harness.persistLatestContent).toHaveBeenCalledTimes(2);

    harness.pendingPersists[1].resolve(true);
    await expect(trailingA).resolves.toBe(true);
  });

  it('leaves the note dirty when an edit lands while the save is running', async () => {
    const harness = saverHarness();
    harness.edit();
    const save = harness.saver.save();
    harness.edit();
    harness.pendingPersists[0].resolve(true);
    await save;
    expect(harness.markClean).not.toHaveBeenCalled();
  });

  it('marks clean when no edit happened since the snapshot', async () => {
    const harness = saverHarness();
    harness.edit();
    const save = harness.saver.save();
    harness.pendingPersists[0].resolve(true);
    await save;
    expect(harness.markClean).toHaveBeenCalledTimes(1);
  });

  it('reports a thrown persist as a failed save without marking clean', async () => {
    const harness = saverHarness();
    const save = harness.saver.save();
    harness.pendingPersists[0].reject(new Error('io'));
    await expect(save).resolves.toBe(false);
    expect(harness.markClean).not.toHaveBeenCalled();
    // A throw breaks the "never throws" contract; it must still reach the user, not vanish.
    expect(harness.reportUnexpectedError).toHaveBeenCalledWith(new Error('io'));
    // The queue is free again after a failure.
    void harness.saver.save();
    expect(harness.persistLatestContent).toHaveBeenCalledTimes(2);
  });
});

describe('createSerializedSaver runExclusive', () => {
  it('waits for the running persist before starting the work', async () => {
    const harness = saverHarness();
    const runningSave = harness.saver.save();
    const work = vi.fn(async () => 'placed');
    const exclusive = harness.saver.runExclusive(work);
    await flushMicrotasks();
    expect(work).not.toHaveBeenCalled();

    harness.pendingPersists[0].resolve(true);
    await runningSave;
    await expect(exclusive).resolves.toBe('placed');
    expect(work).toHaveBeenCalledTimes(1);
  });

  it('holds saves requested during the work and runs one trailing save after release', async () => {
    const harness = saverHarness();
    const workDone = deferred<void>();
    let persistsDuringWork = -1;
    const exclusive = harness.saver.runExclusive(async () => {
      const first = harness.saver.save();
      const second = harness.saver.save();
      expect(first).toBe(second);
      await workDone.promise;
      persistsDuringWork = harness.persistLatestContent.mock.calls.length;
      // Wrapped: returning the promise itself would make the work wait for the held save.
      return { trailingSave: first };
    });
    await flushMicrotasks();
    workDone.resolve();
    const { trailingSave } = await exclusive;
    expect(persistsDuringWork).toBe(0);
    await flushMicrotasks();
    expect(harness.persistLatestContent).toHaveBeenCalledTimes(1);

    harness.pendingPersists[0].resolve(true);
    await expect(trailingSave).resolves.toBe(true);
  });

  it('keeps a trailing save queued before the hold until the work has run', async () => {
    const harness = saverHarness();
    void harness.saver.save();
    const trailingSave = harness.saver.save();
    const order: string[] = [];
    harness.persistLatestContent.mockImplementation(() => {
      order.push('persist');
      const pending = deferred<boolean>();
      harness.pendingPersists.push(pending);
      return pending.promise;
    });
    const exclusive = harness.saver.runExclusive(async () => { order.push('work'); });

    harness.pendingPersists[0].resolve(true);
    await exclusive;
    await flushMicrotasks();
    expect(order).toEqual(['work', 'persist']);
    harness.pendingPersists[1].resolve(true);
    await expect(trailingSave).resolves.toBe(true);
  });

  it('releases the queue when the work throws', async () => {
    const harness = saverHarness();
    let heldSave: Promise<boolean> | null = null;
    const exclusive = harness.saver.runExclusive(async () => {
      heldSave = harness.saver.save();
      throw new Error('refused');
    });
    await expect(exclusive).rejects.toThrow('refused');
    await flushMicrotasks();
    expect(harness.persistLatestContent).toHaveBeenCalledTimes(1);
    harness.pendingPersists[0].resolve(true);
    await expect(heldSave!).resolves.toBe(true);
  });

  it('runs exclusive work one at a time', async () => {
    const harness = saverHarness();
    const firstWorkDone = deferred<void>();
    const secondWork = vi.fn(async () => {});
    const first = harness.saver.runExclusive(() => firstWorkDone.promise);
    const second = harness.saver.runExclusive(secondWork);
    await flushMicrotasks();
    expect(secondWork).not.toHaveBeenCalled();
    firstWorkDone.resolve();
    await first;
    await second;
    expect(secondWork).toHaveBeenCalledTimes(1);
  });
});

describe('awaitAllPendingNoteSaves', () => {
  // The pending-save set is module-wide; a fresh module keeps other tests' unresolved saves out.
  async function freshSaveModule() {
    vi.resetModules();
    return import('./serializedSave');
  }

  it('waits for running and trailing saves, including ones queued while waiting', async () => {
    const { awaitAllPendingNoteSaves, createSerializedSaver: createFreshSaver } = await freshSaveModule();
    const harness = saverHarness(createFreshSaver);
    void harness.saver.save();
    void harness.saver.save();
    let settled = false;
    const waiting = awaitAllPendingNoteSaves().then((persisted) => { settled = true; return persisted; });

    harness.pendingPersists[0].resolve(true);
    await flushMicrotasks();
    expect(settled).toBe(false);
    void harness.saver.save();
    harness.pendingPersists[1].resolve(true);
    await flushMicrotasks();
    expect(settled).toBe(false);
    harness.pendingPersists[2].resolve(true);

    await expect(waiting).resolves.toBe(true);
  });

  it('reports false when a pending save did not persist', async () => {
    const { awaitAllPendingNoteSaves, createSerializedSaver: createFreshSaver } = await freshSaveModule();
    const harness = saverHarness(createFreshSaver);
    void harness.saver.save();
    const waiting = awaitAllPendingNoteSaves();
    harness.pendingPersists[0].resolve(false);
    await expect(waiting).resolves.toBe(false);
  });

  it('resolves true at once when nothing is saving', async () => {
    const { awaitAllPendingNoteSaves } = await freshSaveModule();
    await expect(awaitAllPendingNoteSaves()).resolves.toBe(true);
  });
});
