// Reads one task's checklist and saves ticks on it, one at a time. Quick taps queue: each save
// sends the revision the previous one returned, so none is lost and an index always names the item
// the user saw. A changed checklist drops every queued tick and shows the list as it is now; the
// user ticks again, nothing is retried.
//
// The note may have just been open in the editor. Its unmount save can still be running, and a tick
// landing first would be read as an outside change, so every read and write waits for pending
// saves. If that final save failed, the typed text waits in the recovery store and restoring it
// would write over a tick, so ticking is refused until the user has dealt with it.
//
// The queue outlives the sheet: closing it right after a tap still saves the tap, and a failure
// then shows as a toast.

import { api } from '../../lib/api';
import { StaleChecklistError } from '../../lib/checklistTickErrors';
import { describeError, type DescribedError } from '../../lib/describeError';
import { noteIdentity } from '../../lib/noteDescendants';
import { showErrorToast, showToast } from '../../lib/toastStore';
import { awaitAllPendingNoteSaves } from '../../editor/serializedSave';
import { useUnsavedEditRecoveryStore } from '../../editor/unsavedEditRecovery';
import type { NoteChecklist } from '../../types';

export interface PendingTick {
  itemIndex: number;
  checked: boolean;
}

export type ChecklistNotice =
  | { kind: 'changed_elsewhere' }
  | { kind: 'not_saved'; error: DescribedError };

export interface ChecklistTickState {
  /** `unsaved_edits`: the note's typed text failed to save and still waits to be restored. */
  phase: 'loading' | 'ready' | 'pin_locked' | 'unsaved_edits' | 'failed';
  /** As last stored; null unless `ready`. */
  checklist: NoteChecklist | null;
  /** Ticks not saved yet, oldest first. */
  pendingTicks: readonly PendingTick[];
  notice: ChecklistNotice | null;
  loadError: DescribedError | null;
}

export const INITIAL_CHECKLIST_TICK_STATE: ChecklistTickState = {
  phase: 'loading', checklist: null, pendingTicks: [], notice: null, loadError: null,
};

export interface ChecklistTickQueueOptions {
  noteId: string;
  taskTitle: string;
  onStateChange: (state: ChecklistTickState) => void;
  /** The stored checklist after a tick, or as a refused tick found it. */
  onChecklistRead: (checklist: NoteChecklist) => void;
}

export interface ChecklistTickQueue {
  load: () => Promise<void>;
  tick: (itemIndex: number, checked: boolean) => void;
  /** Resolves once every queued tick is settled: false if one of them was not saved. */
  whenSettled: () => Promise<boolean>;
  /** The sheet closed: report later failures as toasts instead of state. */
  detach: () => void;
}

/** Core's refusal names the lock; its `pin-lock error` prefix also covers an unreadable session. */
const PIN_LOCK_REFUSAL_PATTERN = /pin-lock/i;

const isPinLockRefusal = (error: unknown) => PIN_LOCK_REFUSAL_PATTERN.test(String(error));

// One chain for every sheet: reopening a checklist reads it only after the last sheet's ticks.
let checklistWorkChain: Promise<void> = Promise.resolve();

function runAfterEarlierChecklistWork(work: () => Promise<void>): Promise<void> {
  const run = checklistWorkChain.then(work);
  checklistWorkChain = run.catch(() => {});
  return run;
}

/** Resolves once no checklist read or tick is running or queued. Book switches wait for it, as for
 * pending note saves: a tick sent after the switch would run against the other book. A tick that
 * fails meanwhile reports itself. */
export async function awaitAllPendingChecklistTicks(): Promise<void> {
  let awaitedWork: Promise<void> | null = null;
  while (awaitedWork !== checklistWorkChain) {
    awaitedWork = checklistWorkChain;
    await awaitedWork;
  }
}

async function typedTextIsWaitingToBeRestored(noteId: string): Promise<boolean> {
  await awaitAllPendingNoteSaves();
  const identity = noteIdentity(noteId);
  return Object.keys(useUnsavedEditRecoveryStore.getState().recoveriesByNoteId)
    .some((recoveredNoteId) => noteIdentity(recoveredNoteId) === identity);
}

export function createChecklistTickQueue({
  noteId, taskTitle, onStateChange, onChecklistRead,
}: ChecklistTickQueueOptions): ChecklistTickQueue {
  let state = INITIAL_CHECKLIST_TICK_STATE;
  let detached = false;
  let unsavedTickCount = 0;

  const update = (changes: Partial<ChecklistTickState>) => {
    state = { ...state, ...changes };
    if (!detached) onStateChange(state);
  };

  /** Stops ticking altogether: the items are no longer shown. */
  const stopTicking = (phase: 'pin_locked' | 'unsaved_edits') => {
    unsavedTickCount += state.pendingTicks.length;
    if (detached && state.pendingTicks.length > 0) {
      showToast({
        kind: 'error',
        message: phase === 'pin_locked'
          ? 'A task was locked, so its last ticks were not saved'
          : `“${taskTitle}” has text that could not be saved, so its last ticks were not saved`,
      });
    }
    update({ phase, checklist: null, pendingTicks: [], notice: null });
  };

  const load = () => runAfterEarlierChecklistWork(async () => {
    try {
      if (await typedTextIsWaitingToBeRestored(noteId)) {
        stopTicking('unsaved_edits');
        return;
      }
      update({ phase: 'ready', checklist: await api.noteChecklist(noteId) });
    } catch (error) {
      if (isPinLockRefusal(error)) stopTicking('pin_locked');
      else update({ phase: 'failed', loadError: describeError(error) });
    }
  });

  const saveTick = async (tick: PendingTick) => {
    // Dropped when an earlier tick found the checklist changed or locked.
    if (!state.pendingTicks.includes(tick) || !state.checklist) return;
    const withoutThisTick = () => state.pendingTicks.filter((pending) => pending !== tick);
    try {
      if (await typedTextIsWaitingToBeRestored(noteId)) {
        stopTicking('unsaved_edits');
        return;
      }
      const { checklist } = await api.setChecklistItemChecked(noteId, tick.itemIndex, tick.checked, state.checklist.revision);
      update({ checklist, pendingTicks: withoutThisTick() });
      onChecklistRead(checklist);
    } catch (error) {
      if (error instanceof StaleChecklistError) {
        unsavedTickCount += state.pendingTicks.length;
        update({ checklist: error.currentChecklist, pendingTicks: [], notice: { kind: 'changed_elsewhere' } });
        onChecklistRead(error.currentChecklist);
        if (detached) {
          showToast({ kind: 'error', message: `The checklist of “${taskTitle}” changed, so your last ticks were not saved` });
        }
        return;
      }
      if (isPinLockRefusal(error)) {
        stopTicking('pin_locked');
        return;
      }
      unsavedTickCount += 1;
      update({ pendingTicks: withoutThisTick(), notice: { kind: 'not_saved', error: describeError(error) } });
      if (detached) showErrorToast(error, `Could not save a tick in “${taskTitle}”`);
    }
  };

  return {
    load,
    tick: (itemIndex, checked) => {
      if (state.phase !== 'ready') return;
      const tick: PendingTick = { itemIndex, checked };
      update({ pendingTicks: [...state.pendingTicks, tick], notice: null });
      void runAfterEarlierChecklistWork(() => saveTick(tick));
    },
    whenSettled: async () => {
      const unsavedBefore = unsavedTickCount;
      await checklistWorkChain;
      return unsavedTickCount === unsavedBefore;
    },
    detach: () => { detached = true; },
  };
}
