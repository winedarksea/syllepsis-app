// One status-change path for every task control (Tasks board and list, Notebox rows, the editor's
// property strip): Done on a task with unchecked items opens FinishTaskDialog; every other change,
// and Done with nothing left open, goes straight to the caller's usual write (one click).
// "Finish with follow-up…" opens the dialog on purpose, also for a fully checked or done task whose
// follow-up holds only new work. A finish that saved its follow-up but not the task is resumed by
// the next one of either kind (finishTaskAttempts.ts), never started over or bypassed; after a
// restart the saved follow-up itself says so (interruptedFinish.ts).

import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { api } from '../../lib/api';
import { awaitAllPendingNoteSaves } from '../../editor/serializedSave';
import { checklistProgress as checklistProgressOf, openChecklistItemTexts } from '../../lib/checklistProgress';
import { describeError, type DescribedError } from '../../lib/describeError';
import { mintUlid } from '../../lib/mintUlid';
import { useStore } from '../../lib/store';
import { localDateString } from '../../lib/localDate';
import { showErrorToast, showToast } from '../../lib/toastStore';
import type {
  ChecklistProgress, FinishTaskWithFollowUpOutcome, FinishTaskWithFollowUpRequest, NoteStatus, TaskEntry,
} from '../../types';
import { FinishTaskDialog, type FinishTaskDialogSubject } from './FinishTaskDialog';
import {
  findAttemptedFollowUp, forgetAttempt, sendFinishAttempt, unfinishedAttemptFor, UnfinishedFollowUpError,
  type AttemptedFollowUp,
} from './finishTaskAttempts';
import { findInterruptedFinish } from './interruptedFinish';
import { ResumeFollowUpDialog } from './ResumeFollowUpDialog';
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
  /** Items already checked off, for the dialog's summary. */
  completedCount: number;
  /** Fixed for the dialog's life; an attempt that may have saved keeps it beyond that. */
  followUpUlid: string;
  /** Set while an attempt whose follow-up is (or may be) saved waits to be finished. */
  unfinished: {
    request: FinishTaskWithFollowUpRequest;
    followUp: Exclude<AttemptedFollowUp, { state: 'absent' }>;
    error: DescribedError | null;
  } | null;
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

/** Open items that `carriedItems` did not take, counting identical ones apiece (as core does). */
function leftBehindItems(openItems: readonly string[], carriedItems: readonly string[]): string[] {
  const leftBehind = [...openItems];
  for (const carried of carriedItems) {
    const index = leftBehind.indexOf(carried);
    if (index >= 0) leftBehind.splice(index, 1);
  }
  return leftBehind;
}

function newPendingFinish(subject: FinishTaskSubject, body: string): PendingFinish {
  return {
    subject,
    openItems: openChecklistItemTexts(body),
    completedCount: checklistProgressOf(body).done,
    followUpUlid: mintUlid(),
    unfinished: null,
  };
}

/** Whether a category keeps the new follow-up out of every list. The finish command's own note
 * leaves `hidden_by_categories` empty, so it is read back; failing that, nothing is claimed. */
async function followUpIsHiddenByCategory(followUpId: string): Promise<boolean> {
  try {
    return ((await api.getNote(followUpId)).hidden_by_categories?.length ?? 0) > 0;
  } catch {
    return false;
  }
}

export function useFinishTaskFlow({ applyStatus, runFollowUpWrite, onFinishedWithFollowUp }: FinishTaskFlowOptions): FinishTaskFlow {
  const openEditor = useStore((state) => state.openEditor);
  const [pendingFinish, setPendingFinish] = useState<PendingFinish | null>(null);
  // Read at call time so the callbacks below stay stable across the caller's renders.
  const optionsRef = useRef({ applyStatus, runFollowUpWrite, onFinishedWithFollowUp });
  useEffect(() => {
    optionsRef.current = { applyStatus, runFollowUpWrite, onFinishedWithFollowUp };
  });

  const openDialog = useCallback(
    async (subject: FinishTaskSubject, body: string) => {
      const interrupted = await findInterruptedFinish(subject.noteId);
      setPendingFinish({
        ...newPendingFinish(subject, body),
        ...(interrupted && {
          followUpUlid: interrupted.request.follow_up_ulid, unfinished: { ...interrupted, error: null },
        }),
      });
    },
    [],
  );

  /** True when an earlier attempt took this request over: its dialog opened, or it just finished. */
  const resumeUnfinishedAttempt = useCallback(async (subject: FinishTaskSubject, body: string): Promise<boolean> => {
    const attempt = unfinishedAttemptFor(subject.noteId);
    if (!attempt) return false;
    await attempt.settled;
    if (attempt.finished) return true;
    const followUp = await findAttemptedFollowUp(attempt.request);
    if (followUp.state === 'absent') {
      forgetAttempt(attempt);
      return false;
    }
    setPendingFinish({
      ...newPendingFinish(subject, body),
      followUpUlid: attempt.request.follow_up_ulid,
      unfinished: { request: attempt.request, followUp, error: null },
    });
    return true;
  }, []);

  const requestStatusChange = useCallback(async (subject: FinishTaskSubject, status: NoteStatus | null) => {
    // An unfinished attempt is looked at even when every item has been ticked since.
    const nothingToAsk = hasNothingOpen(subject.checklistProgress) && !unfinishedAttemptFor(subject.noteId);
    if (status !== 'done' || nothingToAsk) {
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
    // Checked before awaiting, so the usual Done from the open editor applies at once.
    if (body !== null && unfinishedAttemptFor(subject.noteId) && await resumeUnfinishedAttempt(subject, body)) return;
    // A locked task has no readable items; a follow-up would have to copy ciphertext.
    if (body === null || openChecklistItemTexts(body).length === 0) {
      await optionsRef.current.applyStatus(subject.noteId, status);
      return;
    }
    await openDialog(subject, body);
  }, [openDialog, resumeUnfinishedAttempt]);

  const requestFinishWithFollowUp = useCallback(async (subject: FinishTaskSubject) => {
    try {
      const body = subject.bodyMarkdown !== undefined ? subject.bodyMarkdown : await storedBodyOf(subject.noteId);
      if (body === null) {
        showToast({ kind: 'info', message: 'This task is locked, so it cannot be finished with a follow-up.' });
        return;
      }
      if (await resumeUnfinishedAttempt(subject, body)) return;
      await openDialog(subject, body);
    } catch (error) {
      showErrorToast(error, `Could not read ${subject.title} to prepare a follow-up`);
    }
  }, [openDialog, resumeUnfinishedAttempt]);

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
    let outcome: FinishTaskWithFollowUpOutcome;
    try {
      outcome = await sendFinishAttempt(request, () => (runWrite ? runWrite(write) : write()));
    } catch (error) {
      if (error instanceof UnfinishedFollowUpError && error.followUp.state !== 'absent') {
        const unfinished = { request, followUp: error.followUp, error: describeError(error.message) };
        setPendingFinish((current) => current && { ...current, unfinished });
        return;
      }
      throw error;
    }
    setPendingFinish(null);
    optionsRef.current.onFinishedWithFollowUp?.(outcome);
    const hidden = await followUpIsHiddenByCategory(outcome.follow_up.id);
    showToast({
      kind: 'success',
      message: `${wasAlreadyDone ? '' : 'Finished. '}Follow-up “${outcome.follow_up.title || 'Untitled task'}” created.${
        hidden ? ' A category hides it from lists, like this task.' : ''}`,
      action: {
        label: 'Open follow-up',
        accessibleLabel: `Open the follow-up ${outcome.follow_up.title}`,
        onAction: () => openEditor(outcome.follow_up.id),
      },
    });
  }, [openEditor, pendingFinish]);

  /** The same follow-up and items again; only the day may have moved on. */
  const tryUnfinishedAttemptAgain = useCallback(async () => {
    const request = pendingFinish?.unfinished?.request;
    if (!request) return;
    try {
      await finishWithFollowUp({ ...request, today_date: localDateString() });
    } catch (error) {
      // It turned out nothing was saved, so the writer can choose afresh.
      setPendingFinish((current) => current && { ...current, followUpUlid: mintUlid(), unfinished: null });
      showErrorToast(error, 'No follow-up was saved, so the task is as it was');
    }
  }, [finishWithFollowUp, pendingFinish]);

  const renderDialog = ({ subject, openItems, completedCount, followUpUlid, unfinished }: PendingFinish) => (unfinished ? (
    <ResumeFollowUpDialog
      subject={subject}
      request={unfinished.request}
      followUp={unfinished.followUp}
      leftBehindItems={leftBehindItems(openItems, unfinished.request.carried_items)}
      error={unfinished.error}
      onClose={closeDialog}
      onOpenFollowUp={(noteId) => {
        closeDialog();
        openEditor(noteId);
      }}
      onTryAgain={tryUnfinishedAttemptAgain}
    />
  ) : (
    <FinishTaskDialog
      key={followUpUlid}
      subject={subject}
      openItems={openItems}
      completedCount={completedCount}
      followUpUlid={followUpUlid}
      onKeepActive={closeDialog}
      onMarkDoneWithoutFollowUp={markDoneWithoutFollowUp}
      onFinishWithFollowUp={finishWithFollowUp}
    />
  ));
  const finishTaskDialog = pendingFinish && renderDialog(pendingFinish);

  return { requestStatusChange, requestFinishWithFollowUp, finishTaskDialog };
}
