// Opened when a task is marked Done while checklist items are still unchecked, or by "Finish with
// follow-up…" on any task (a fully checked or done one then holds only new work): keep it as it is,
// or finish it and carry the chosen items (plus newly typed work) into a follow-up to-do that
// links back. The preview shows exactly what the follow-up will hold. The original's body is never
// edited; its unchecked items stay where they are.
//
// The follow-up's id is minted once per dialog (by the caller) and resent on every attempt, so
// pressing the button again after a failure never creates a second follow-up. A failed attempt may
// already have saved the follow-up (core then reuses it as saved), so the choices freeze after a
// failure: a retry can only send what the preview shows, never silently drop later edits.

import { useEffect, useId, useRef, useState } from 'react';
import { Dialog } from '../../components/Dialog';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { categoryNamesVisibleInLists } from '../../lib/categoryVisibility';
import { describeError, type DescribedError } from '../../lib/describeError';
import { FOLLOW_UP_LINK_BACK_PREFIX, newWorkItems, suggestedFollowUpTitle } from '../../lib/followUpBody';
import { localDateString } from '../../lib/localDate';
import { useStore } from '../../lib/store';
import type { FinishTaskWithFollowUpRequest } from '../../types';
import { describeContinuationCounts, describeHandoffCounts } from './taskHandoff';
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
  /** Sends the request; a throw keeps the dialog open with the error, ready to retry. */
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
  const choicesFrozen = submitting || submitError !== null;
  const declaredCategories = useStore((state) => state.categories);
  // The follow-up inherits every category; the preview names only those lists may show.
  const previewCategories = categoryNamesVisibleInLists(subject.categories, declaredCategories);
  const submitErrorRef = useRef<HTMLDivElement>(null);
  // The error sits below the preview; on a phone the dialog body is scrolled to the form, so bring
  // it into view or a failed attempt looks like nothing happened.
  useEffect(() => {
    if (submitError) submitErrorRef.current?.scrollIntoView?.({ block: 'nearest' });
  }, [submitError]);

  const carriedItems = openItems.filter((_, index) => chosenItemIndexes.has(index));
  const addedItems = newWorkItems(typedNewWork);
  const followUpItems = [...carriedItems, ...addedItems];
  const canFinishWithFollowUp = followUpItems.length > 0 && !submitting;
  const unfinishedCount = openItems.length;
  const alreadyDone = subject.alreadyDone === true;
  // The same words the task and its follow-up show afterwards.
  const originalSummary = describeHandoffCounts({
    completed_count: completedCount, carried_count: carriedItems.length,
    left_behind_count: unfinishedCount - carriedItems.length, new_count: addedItems.length,
  });
  const followUpSummary = describeContinuationCounts({ copied_count: carriedItems.length, new_count: addedItems.length });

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
        <fieldset className="finish-task-dialog__items" disabled={choicesFrozen}>
          <legend className="finish-task-dialog__label">Carry to the follow-up</legend>
          {openItems.map((item, index) => (
            <label key={index} className="finish-task-dialog__item">
              <input type="checkbox" checked={chosenItemIndexes.has(index)} onChange={() => toggleItem(index)} />
              <span>{item}</span>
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
          disabled={choicesFrozen}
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
          disabled={choicesFrozen}
        />
      </div>

      <section className="finish-task-dialog__preview" aria-label="Follow-up preview">
        <h3 className="finish-task-dialog__label">Preview</h3>
        {followUpItems.length > 0 && (
          <p className="finish-task-dialog__preview-summary">
            <span>This task: Done · {originalSummary}</span>
            <span>Follow-up: {followUpSummary}</span>
          </p>
        )}
        <p className="finish-task-dialog__preview-title">{followUpTitle.trim() || 'Untitled task'}</p>
        {followUpItems.length > 0 ? (
          <ul className="finish-task-dialog__preview-items">
            {followUpItems.map((item, index) => <li key={index}>{item}</li>)}
          </ul>
        ) : (
          <p className="finish-task-dialog__hint">Choose an item or type new work to create a follow-up.</p>
        )}
        <p className="finish-task-dialog__hint">
          {previewCategories.length > 0
            ? `Categories: ${previewCategories.map((category) => `#${category}`).join(' ')}`
            : 'No categories'}
        </p>
        <p className="finish-task-dialog__hint">{FOLLOW_UP_LINK_BACK_PREFIX}“{subject.title}” (link)</p>
      </section>

      {submitError && (
        <div ref={submitErrorRef}>
          <DescribedErrorMessage
            className="finish-task-dialog__error"
            prefix={alreadyDone ? 'The follow-up was not finished: ' : 'The task is still open: '}
            error={submitError}
          />
          <p className="finish-task-dialog__hint">
            Part of it may already be saved, so trying again finishes it exactly as previewed.
          </p>
        </div>
      )}
    </Dialog>
  );
}
