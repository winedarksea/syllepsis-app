import { describe, expect, it } from 'vitest';
import { createSecondaryLoadQueue } from './useDeferredNoteSecondaryLoads';

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => { resolve = done; });
  return { promise, resolve };
}

async function flushMicrotasks() {
  for (let round = 0; round < 5; round += 1) await Promise.resolve();
}

describe('createSecondaryLoadQueue', () => {
  it('runs loads one at a time in priority order, not enqueue order', async () => {
    const queue = createSecondaryLoadQueue();
    const started: string[] = [];
    const first = deferred();
    queue.enqueue(3, async () => { started.push('overlap'); });
    queue.enqueue(1, async () => { started.push('commentary'); await first.promise; });
    queue.enqueue(2, async () => { started.push('activity'); });
    await flushMicrotasks();
    expect(started).toEqual(['commentary']);

    first.resolve();
    await flushMicrotasks();
    expect(started).toEqual(['commentary', 'activity', 'overlap']);
  });

  it('drops pending loads on close and on cancel, and keeps going after a rejection', async () => {
    const queue = createSecondaryLoadQueue();
    const started: string[] = [];
    queue.enqueue(0, async () => { started.push('failing'); throw new Error('boom'); });
    const cancelRelated = queue.enqueue(1, async () => { started.push('related'); });
    queue.enqueue(2, async () => { started.push('overlap'); });
    cancelRelated();
    await flushMicrotasks();
    expect(started).toEqual(['failing', 'overlap']);

    const blocker = deferred();
    queue.enqueue(0, () => blocker.promise);
    queue.enqueue(1, async () => { started.push('after-close'); });
    queue.close();
    blocker.resolve();
    await flushMicrotasks();
    queue.enqueue(0, async () => { started.push('enqueued-after-close'); });
    await flushMicrotasks();
    expect(started).toEqual(['failing', 'overlap']);
  });
});
