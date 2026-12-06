import { describe, expect, it, vi } from 'vitest';
import { createSerializedSaver } from './serializedSave';
import { deferred } from './editorTestFixtures';

function saverHarness() {
  const pendingPersists: Array<ReturnType<typeof deferred<boolean>>> = [];
  let editRevision = 0;
  const markClean = vi.fn();
  const reportUnexpectedError = vi.fn();
  const persistLatestContent = vi.fn(() => {
    const pending = deferred<boolean>();
    pendingPersists.push(pending);
    return pending.promise;
  });
  const saver = createSerializedSaver({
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
