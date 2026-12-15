// One status-change path for every task control (Tasks board and list, Notebox rows, the editor's
// property strip): Done on a task with unchecked items opens FinishTaskDialog; every other change,
// and Done with nothing left open, goes straight to the caller's usual write (one click).
// "Finish with follow-up…" opens the dialog on purpose, also for a fully checked or done task whose
// follow-up holds only new work.

import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { api } from '../../lib/api';
import { awaitAllPendingNoteSaves } from '../../editor/serializedSave';
import { checklistProgress as checklistProgressOf, openChecklistItemTexts } from '../../lib/checklistProgress';
import { mintUlid } from '../../lib/mintUlid';
import { useStore } from '../../lib/store';
import { showErrorToast, showToast } from '../../lib/toastStore';
import type {
  ChecklistProgress, FinishTaskWithFollowUpOutcome, FinishTaskWithFollowUpRequest, NoteStatus, TaskEntry,
} from '../../types';
import { FinishTaskDialog, type FinishTaskDialogSubject } from './FinishTaskDialog';
import { taskDisplayTitle } from './taskModel';

export interface FinishTaskSubject extends FinishTaskDialogSubject {
  /** The body when the caller already has it (the editor's live text); null when it cannot be read
   * (PIN-locked). Left out: read from the backend when Done is chosen. */
  bodyMarkdown?: string | null;
  /** Checklist counts known without the body (from `task_list`): a task with nothing open skips
   * the body read. */
  checklistProgress?: ChecklistProgress | null;
}

/** A Tasks view entry as a finish subject: its progress lets a fully checked task skip the read. */
export function finishTaskSubjectFromTaskEntry(task: TaskEntry): FinishTaskSubject {
  return {
    noteId: task.id, title: taskDisplayTitle(task), categories: task.categories,
    alreadyDone: task.status === 'done', checklistProgress: task.progress ?? null,
  };
}

export type FollowUpWrite = () => Promise<FinishTaskWithFollowUpOutcome>;

export interface FinishTaskFlowOptions {
  /** The caller's usual status write, for every change except finishing with a follow-up. */
  applyStatus: (noteId: string, status: NoteStatus | null) => void | Promise<void>;
  /** Wraps the follow-up write: the editor saves its draft first, holds autosave and adopts the
   * closed original. Without it the write runs as is. */
  runFollowUpWrite?: (write: FollowUpWrite) => Promise<FinishTaskWithFollowUpOutcome>;
  /** After the follow-up was created and the original closed (lists refresh here). */
  onFinishedWithFollowUp?: (outcome: FinishTaskWithFollowUpOutcome) => void;
}

interface PendingFinish {
  subject: FinishTaskSubject;
  openItems: string[];
  /** Items already checked off, for the preview's summary. */
  completedCount: number;
  /** Fixed for the dialog's life, so every retry names the same follow-up. */
  followUpUlid: string;
}

export interface FinishTaskFlow {
  requestStatusChange: (subject: FinishTaskSubject, status: NoteStatus | null) => Promise<void>;
  /** Opens the dialog whatever is left unchecked. Offer it where `followUpChoiceLabel` has a label. */
  requestFinishWithFollowUp: (subject: FinishTaskSubject) => Promise<void>;
  /** Render this once beside the controls that call the two above. */
  finishTaskDialog: ReactNode;
}

const hasNothingOpen = (progress: ChecklistProgress | null | undefined) =>
  progress !== undefined && (progress === null || progress.done >= progress.total);

/** The task's body as the backend stores it, or null when it is PIN-locked. Unlocked or not, core
 * refuses a follow-up from a PIN-locked task (its items are ciphertext on disk), so Done on one
 * stays a plain change, as in every other entry point. */
async function storedBodyOf(noteId: string): Promise<string | null> {
  // The editor may have just closed on this note: its last save holds the newest items.
  await awaitAllPendingNoteSaves();
  const note = await api.getNote(noteId);
  return note.pin_locked ? null : note.body;
}

export function useFinishTaskFlow({ applyStatus, runFollowUpWrite, onFinishedWithFollowUp }: FinishTaskFlowOptions): FinishTaskFlow {
  const openEditor = useStore((state) => state.openEditor);
  const [pendingFinish, setPendingFinish] = useState<PendingFinish | null>(null);
  // Read at call time so the callbacks below stay stable across the caller's renders.
  const optionsRef = useRef({ applyStatus, runFollowUpWrite, onFinishedWithFollowUp });
  useEffect(() => {
    optionsRef.current = { applyStatus, runFollowUpWrite, onFinishedWithFollowUp };
  });

  const openDialog = useCallback((subject: FinishTaskSubject, body: string) => setPendingFinish({
    subject,
    openItems: openChecklistItemTexts(body),
    completedCount: checklistProgressOf(body).done,
    followUpUlid: mintUlid(),
  }), []);

  const requestStatusChange = useCallback(async (subject: FinishTaskSubject, status: NoteStatus | null) => {
    if (status !== 'done' || hasNothingOpen(subject.checklistProgress)) {
      await optionsRef.current.applyStatus(subject.noteId, status);
      return;
    }
    let body: string | null;
    try {
      body = subject.bodyMarkdown !== undefined ? subject.bodyMarkdown : await storedBodyOf(subject.noteId);
    } catch (error) {
      // Without the body the unchecked items are unknown; marking Done blind could drop them.
      showErrorToast(error, `Could not read ${subject.title} to check its unfinished items`);
      return;
    }
    // A locked task has no readable items; a follow-up would have to copy ciphertext.
    if (body === null || openChecklistItemTexts(body).length === 0) {
      await optionsRef.current.applyStatus(subject.noteId, status);
      return;
    }
    openDialog(subject, body);
  }, [openDialog]);

  const requestFinishWithFollowUp = useCallback(async (subject: FinishTaskSubject) => {
    try {
      const body = subject.bodyMarkdown !== undefined ? subject.bodyMarkdown : await storedBodyOf(subject.noteId);
      if (body === null) {
        showToast({ kind: 'info', message: 'This task is locked, so it cannot be finished with a follow-up.' });
        return;
      }
      openDialog(subject, body);
    } catch (error) {
      showErrorToast(error, `Could not read ${subject.title} to prepare a follow-up`);
    }
  }, [openDialog]);

  const closeDialog = useCallback(() => setPendingFinish(null), []);

  const markDoneWithoutFollowUp = useCallback(() => {
    if (!pendingFinish) return;
    setPendingFinish(null);
    void optionsRef.current.applyStatus(pendingFinish.subject.noteId, 'done');
  }, [pendingFinish]);

  const finishWithFollowUp = useCallback(async (request: FinishTaskWithFollowUpRequest) => {
    const wasAlreadyDone = pendingFinish?.subject.alreadyDone === true;
    const write: FollowUpWrite = () => api.finishTaskWithFollowUp(request);
    const runWrite = optionsRef.current.runFollowUpWrite;
    const outcome = await (runWrite ? runWrite(write) : write());
    setPendingFinish(null);
    optionsRef.current.onFinishedWithFollowUp?.(outcome);
    showToast({
      kind: 'success',
      message: `${wasAlreadyDone ? '' : 'Finished. '}Follow-up “${outcome.follow_up.title || 'Untitled task'}” created.`,
      action: {
        label: 'Open follow-up',
        accessibleLabel: `Open the follow-up ${outcome.follow_up.title}`,
        onAction: () => openEditor(outcome.follow_up.id),
      },
    });
  }, [openEditor, pendingFinish]);

  const finishTaskDialog = pendingFinish ? (
    <FinishTaskDialog
      key={pendingFinish.followUpUlid}
      subject={pendingFinish.subject}
      openItems={pendingFinish.openItems}
      completedCount={pendingFinish.completedCount}
      followUpUlid={pendingFinish.followUpUlid}
      onKeepActive={closeDialog}
      onMarkDoneWithoutFollowUp={markDoneWithoutFollowUp}
      onFinishWithFollowUp={finishWithFollowUp}
    />
  ) : null;

  return { requestStatusChange, requestFinishWithFollowUp, finishTaskDialog };
}
