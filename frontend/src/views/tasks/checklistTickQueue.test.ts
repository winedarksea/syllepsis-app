// Ticks save in order with the newest revision, are never retried on a changed checklist, and never
// race the editor's last save of the same note.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createSerializedSaver } from '../../editor/serializedSave';
import { useUnsavedEditRecoveryStore } from '../../editor/unsavedEditRecovery';
import { api } from '../../lib/api';
import { StaleChecklistError } from '../../lib/checklistTickErrors';
import { useToastStore } from '../../lib/toastStore';
import type { NoteChecklist, NoteDto } from '../../types';
import { createChecklistTickQueue, type ChecklistTickState } from './checklistTickQueue';

vi.mock('@tauri-apps/api/app', () => ({ onBackButtonPress: vi.fn() }));
vi.mock('../../lib/api', () => ({ api: { noteChecklist: vi.fn(), setChecklistItemChecked: vi.fn() } }));

const NOTE_ID = 'note-task-01jf0000000000000000000001';
const PIN_LOCK_REFUSAL = 'pin-lock error: the checklist of a PIN-locked note cannot be read or ticked; unlock the note first';

/** A stored checklist of identical labels; its revision spells out which items are checked. */
let storedChecks: boolean[];
function storedChecklist(): NoteChecklist {
  return {
    note_id: NOTE_ID,
    revision: storedChecks.map((checked) => (checked ? 'x' : '-')).join(''),
    items: storedChecks.map((checked, index) => ({ index, status: checked ? 'done' : 'open', text: 'Water the plants' })),
    progress: { done: storedChecks.filter(Boolean).length, total: storedChecks.length },
  };
}

function openQueue() {
  const states: ChecklistTickState[] = [];
  const onChecklistRead = vi.fn();
  const queue = createChecklistTickQueue({
    noteId: NOTE_ID, taskTitle: 'Garden', onStateChange: (state) => { states.push(state); }, onChecklistRead,
  });
  return { queue, onChecklistRead, latest: () => states.at(-1)! };
}

beforeEach(() => {
  storedChecks = [false, false, false];
  vi.mocked(api.noteChecklist).mockReset().mockImplementation(async () => storedChecklist());
  vi.mocked(api.setChecklistItemChecked).mockReset().mockImplementation(async (_noteId, itemIndex, checked, expectedRevision) => {
    if (storedChecklist().revision !== expectedRevision) throw new StaleChecklistError('changed', storedChecklist());
    storedChecks[itemIndex] = checked;
    return { note: {} as NoteDto, checklist: storedChecklist() };
  });
});

afterEach(() => {
  useUnsavedEditRecoveryStore.setState({ recoveriesByNoteId: {} });
  useToastStore.getState().dismissAllToasts();
});

describe('checklist tick queue', () => {
  it('saves quick taps one after another, each with the revision the last one returned', async () => {
    const { queue, latest } = openQueue();
    await queue.load();
    queue.tick(2, true);
    queue.tick(0, true);
    queue.tick(2, false);
    expect(latest().pendingTicks).toHaveLength(3);

    expect(await queue.whenSettled()).toBe(true);
    expect(vi.mocked(api.setChecklistItemChecked).mock.calls.map(([, index, checked, revision]) => [index, checked, revision]))
      .toEqual([[2, true, '---'], [0, true, '--x'], [2, false, 'x-x']]);
    expect(storedChecks).toEqual([true, false, false]);
    expect(latest()).toMatchObject({ phase: 'ready', pendingTicks: [], notice: null });
  });

  it('on a changed checklist shows the current one, drops the queued ticks and retries nothing', async () => {
    const { queue, latest, onChecklistRead } = openQueue();
    await queue.load();
    storedChecks = [true, false];
    queue.tick(1, true);
    queue.tick(2, true);

    expect(await queue.whenSettled()).toBe(false);
    expect(api.setChecklistItemChecked).toHaveBeenCalledTimes(1);
    expect(latest()).toMatchObject({ checklist: storedChecklist(), pendingTicks: [], notice: { kind: 'changed_elsewhere' } });
    expect(onChecklistRead).toHaveBeenCalledWith(storedChecklist());

    // The user's next tap works against what is shown now.
    queue.tick(1, true);
    expect(await queue.whenSettled()).toBe(true);
    expect(storedChecks).toEqual([true, true]);
    expect(latest().notice).toBeNull();
  });

  it('a failed tick goes back to what is stored and the next one still saves', async () => {
    const { queue, latest } = openQueue();
    await queue.load();
    vi.mocked(api.setChecklistItemChecked).mockRejectedValueOnce('disk full');
    queue.tick(0, true);
    queue.tick(1, true);
    expect(await queue.whenSettled()).toBe(false);
    expect(storedChecks).toEqual([false, true, false]);
    expect(latest().notice).toMatchObject({ kind: 'not_saved' });
  });

  it('keeps saving after the sheet closed, and reports a late failure as a toast', async () => {
    const { queue } = openQueue();
    await queue.load();
    queue.tick(0, true);
    queue.tick(1, true);
    vi.mocked(api.setChecklistItemChecked).mockRejectedValueOnce('disk full');
    queue.detach();
    await queue.whenSettled();
    expect(storedChecks).toEqual([false, true, false]);
    expect(useToastStore.getState().queuedToasts.at(-1)?.kind).toBe('error');
  });

  it('a reopened sheet reads only after the closed one saved its ticks', async () => {
    const first = openQueue();
    await first.queue.load();
    first.queue.tick(0, true);
    first.queue.detach();
    const second = openQueue();
    await second.queue.load();
    expect(second.latest().checklist?.progress.done).toBe(1);
  });

  it('shows no items of a PIN-locked task, also when it is locked between two ticks', async () => {
    vi.mocked(api.noteChecklist).mockRejectedValueOnce(PIN_LOCK_REFUSAL);
    const locked = openQueue();
    await locked.queue.load();
    expect(locked.latest()).toMatchObject({ phase: 'pin_locked', checklist: null });

    const open = openQueue();
    await open.queue.load();
    vi.mocked(api.setChecklistItemChecked).mockRejectedValueOnce(PIN_LOCK_REFUSAL);
    open.queue.tick(0, true);
    open.queue.tick(1, true);
    await open.queue.whenSettled();
    expect(open.latest()).toMatchObject({ phase: 'pin_locked', checklist: null, pendingTicks: [] });
    expect(api.setChecklistItemChecked).toHaveBeenCalledTimes(1);
  });
});

describe('the same note just left the editor', () => {
  function editorSaveStillRunning() {
    let finishSave: (persisted: boolean) => void = () => {};
    const saver = createSerializedSaver({
      persistLatestContent: () => new Promise((resolve) => { finishSave = resolve; }),
      readEditRevision: () => 1, markClean: () => {}, reportUnexpectedError: () => {},
    });
    const save = saver.save();
    return { save, finish: (persisted: boolean) => finishSave(persisted) };
  }

  it('reads and ticks only after the typed text is on disk', async () => {
    const editorSave = editorSaveStillRunning();
    const { queue, latest } = openQueue();
    const loading = queue.load();
    await new Promise((resolve) => { setTimeout(resolve, 0); });
    expect(api.noteChecklist).not.toHaveBeenCalled();

    storedChecks = [false, false, false, false];
    editorSave.finish(true);
    await loading;
    expect(latest().checklist?.items).toHaveLength(4);

    const laterSave = editorSaveStillRunning();
    queue.tick(0, true);
    await new Promise((resolve) => { setTimeout(resolve, 0); });
    expect(api.setChecklistItemChecked).not.toHaveBeenCalled();
    laterSave.finish(true);
    expect(await queue.whenSettled()).toBe(true);
    expect(storedChecks[0]).toBe(true);
  });

  it('refuses to tick while text that failed to save waits to be restored over the note', async () => {
    useUnsavedEditRecoveryStore.getState().recordFailedFinalSave({
      noteId: NOTE_ID, failureMessage: 'disk full', title: 'Garden', summary: '', body: '- [ ] typed', isTableCsv: false,
    });
    const { queue, latest } = openQueue();
    await queue.load();
    expect(latest()).toMatchObject({ phase: 'unsaved_edits', checklist: null });
    queue.tick(0, true);
    await queue.whenSettled();
    expect(api.setChecklistItemChecked).not.toHaveBeenCalled();
  });
});
