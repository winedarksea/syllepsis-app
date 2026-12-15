// Opened when a task is marked Done while checklist items are still unchecked, or by "Finish with
// follow-up…" on any task (a fully checked or done one then holds only new work): keep it as it is,
// or finish it and carry the chosen items (plus newly typed work) into a follow-up to-do that
// links back. The preview shows exactly what the follow-up will hold. The original's body is never
// edited; its unchecked items stay where they are.
//
// A failure keeps this dialog, with its choices open to change, only when nothing was saved. When
// the follow-up was or may have been written, the caller shows ResumeFollowUpDialog instead.

import { useEffect, useId, useRef, useState } from 'react';
import { Dialog } from '../../components/Dialog';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { describeError, type DescribedError } from '../../lib/describeError';
import { newWorkItems, suggestedFollowUpTitle } from '../../lib/followUpBody';
import { localDateString } from '../../lib/localDate';
import type { FinishTaskWithFollowUpRequest } from '../../types';
import { shownChecklistItemText } from './checklistItemText';
import { FollowUpPreview } from './FollowUpPreview';
import './FinishTaskDialog.css';

export interface FinishTaskDialogSubject {
  noteId: string;
  title: string;
  categories: readonly string[];
  /** The task is Done already and only gets a follow-up. */
  alreadyDone?: boolean;
}

interface FinishTaskDialogProps {
  subject: FinishTaskDialogSubject;
  /** The task's unchecked items, in order (all chosen at first). */
  openItems: readonly string[];
  /** The task's checked items, for the summary. */
  completedCount: number;
  followUpUlid: string;
  onKeepActive: () => void;
  onMarkDoneWithoutFollowUp: () => void;
  /** Sends the request; a throw means nothing was saved and shows the error, ready to retry. */
  onFinishWithFollowUp: (request: FinishTaskWithFollowUpRequest) => Promise<void>;
}

const NEW_WORK_ROWS = 3;

export function FinishTaskDialog({
  subject, openItems, completedCount, followUpUlid, onKeepActive, onMarkDoneWithoutFollowUp, onFinishWithFollowUp,
}: FinishTaskDialogProps) {
  const fieldId = useId();
  const [chosenItemIndexes, setChosenItemIndexes] = useState<ReadonlySet<number>>(
    () => new Set(openItems.map((_, index) => index)),
  );
  const [followUpTitle, setFollowUpTitle] = useState(() => suggestedFollowUpTitle(subject.title));
  const [typedNewWork, setTypedNewWork] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<DescribedError | null>(null);
  const submitErrorRef = useRef<HTMLDivElement>(null);
  // The error sits below the preview; on a phone the dialog body is scrolled to the form, so bring
  // it into view or a failed attempt looks like nothing happened.
  useEffect(() => {
    if (submitError) submitErrorRef.current?.scrollIntoView?.({ block: 'nearest' });
  }, [submitError]);

  const carriedItems = openItems.filter((_, index) => chosenItemIndexes.has(index));
  const addedItems = newWorkItems(typedNewWork);
  const canFinishWithFollowUp = carriedItems.length + addedItems.length > 0 && !submitting;
  const unfinishedCount = openItems.length;
  const alreadyDone = subject.alreadyDone === true;

  const toggleItem = (index: number) => {
    setChosenItemIndexes((current) => {
      const next = new Set(current);
      if (next.has(index)) next.delete(index);
      else next.add(index);
      return next;
    });
  };

  const finishWithFollowUp = async () => {
    if (!canFinishWithFollowUp) return;
    setSubmitting(true);
    setSubmitError(null);
    try {
      await onFinishWithFollowUp({
        original_id: subject.noteId,
        follow_up_ulid: followUpUlid,
        follow_up_title: followUpTitle.trim(),
        carried_items: carriedItems,
        new_items: addedItems,
        categories: [...subject.categories],
        today_date: localDateString(),
      });
    } catch (error) {
      setSubmitError(describeError(error));
      setSubmitting(false);
    }
  };

  return (
    <Dialog
      open
      onClose={onKeepActive}
      dismissible={!submitting}
      closeOnBackdropClick={false}
      size="lg"
      className="finish-task-dialog"
      title={alreadyDone ? `Add a follow-up to “${subject.title}”` : `Finish “${subject.title}”?`}
      onSubmit={(event) => {
        event.preventDefault();
        void finishWithFollowUp();
      }}
      actions={(
        <>
          {!alreadyDone && (
            <button type="button" className="btn btn--ghost" onClick={onMarkDoneWithoutFollowUp} disabled={submitting}>
              Mark done without follow-up
            </button>
          )}
          <button type="button" className="btn" onClick={onKeepActive} disabled={submitting}>
            {alreadyDone ? 'Cancel' : 'Keep active'}
          </button>
          <button type="submit" className="btn btn--primary" disabled={!canFinishWithFollowUp}>
            {submitting ? 'Creating follow-up…' : alreadyDone ? 'Create follow-up' : 'Finish and create follow-up'}
          </button>
        </>
      )}
    >
      <p className="finish-task-dialog__lead">
        {unfinishedCount === 0 ? 'Nothing is left unchecked. Type the new work for a follow-up task.' : (
          <>
            {unfinishedCount === 1 ? '1 item is' : `${unfinishedCount} items are`} still unchecked.
            They stay in this task as they are; the ones you choose are copied to a new follow-up task.
          </>
        )}
      </p>

      {unfinishedCount > 0 && (
        <fieldset className="finish-task-dialog__items" disabled={submitting}>
          <legend className="finish-task-dialog__label">Carry to the follow-up</legend>
          {openItems.map((item, index) => (
            <label key={index} className="finish-task-dialog__item">
              <input type="checkbox" checked={chosenItemIndexes.has(index)} onChange={() => toggleItem(index)} />
              <span>{shownChecklistItemText(item)}</span>
            </label>
          ))}
        </fieldset>
      )}

      <div className="finish-task-dialog__field">
        <label className="finish-task-dialog__label" htmlFor={`${fieldId}-title`}>Follow-up title</label>
        <input
          id={`${fieldId}-title`}
          className="finish-task-dialog__input"
          value={followUpTitle}
          onChange={(event) => setFollowUpTitle(event.target.value)}
          // Enter would submit the form and close the task; finishing takes the explicit button.
          onKeyDown={(event) => { if (event.key === 'Enter') event.preventDefault(); }}
          disabled={submitting}
        />
      </div>

      <div className="finish-task-dialog__field">
        <label className="finish-task-dialog__label" htmlFor={`${fieldId}-new-work`}>New work (one item per line)</label>
        <textarea
          id={`${fieldId}-new-work`}
          className="finish-task-dialog__input"
          rows={NEW_WORK_ROWS}
          value={typedNewWork}
          onChange={(event) => setTypedNewWork(event.target.value)}
          disabled={submitting}
        />
      </div>

      <FollowUpPreview
        originalTitle={subject.title}
        followUpTitle={followUpTitle}
        counts={{
          completed_count: completedCount, carried_count: carriedItems.length,
          left_behind_count: unfinishedCount - carriedItems.length, new_count: addedItems.length,
        }}
        items={[...carriedItems, ...addedItems]}
        categories={subject.categories}
      />

      {submitError && (
        <div ref={submitErrorRef}>
          <DescribedErrorMessage
            className="finish-task-dialog__error"
            prefix={alreadyDone ? 'The follow-up was not created: ' : 'The task is still open: '}
            error={submitError}
          />
          <p className="finish-task-dialog__hint">
            No follow-up was saved. You can change the choices above or try again.
          </p>
        </div>
      )}
    </Dialog>
  );
}
