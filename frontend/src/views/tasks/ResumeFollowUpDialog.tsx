// Shown instead of FinishTaskDialog while an earlier "Finish and create follow-up" is unfinished:
// the follow-up is (or may be) saved, but the task was not closed. The only way on is the same
// attempt again, with its items fixed, because a fresh one would leave two follow-ups and a plain
// Done would leave the first unrecorded. To change the items, the writer edits the follow-up; to
// drop it, they trash it, and the task can then be finished as usual.

import { useEffect, useRef, useState } from 'react';
import { Dialog } from '../../components/Dialog';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import type { DescribedError } from '../../lib/describeError';
import type { FinishTaskWithFollowUpRequest } from '../../types';
import type { AttemptedFollowUp } from './finishTaskAttempts';
import type { FinishTaskDialogSubject } from './FinishTaskDialog';
import { shownChecklistItemText } from './checklistItemText';
import { FinishTaskOutcome, FollowUpCountsLine } from './FinishTaskOutcome';
import './FinishTaskDialog.css';

interface ResumeFollowUpDialogProps {
  subject: FinishTaskDialogSubject;
  request: FinishTaskWithFollowUpRequest;
  followUp: Exclude<AttemptedFollowUp, { state: 'absent' }>;
  /** Unchecked items the follow-up did not take. */
  leftBehindItems: readonly string[];
  /** The last send's failure; null when an earlier attempt is being reopened. */
  error: DescribedError | null;
  onClose: () => void;
  onOpenFollowUp: (noteId: string) => void;
  /** Never throws: a failure comes back as a new `error`. */
  onTryAgain: () => Promise<void>;
}

export function ResumeFollowUpDialog({
  subject, request, followUp, leftBehindItems, error, onClose, onOpenFollowUp, onTryAgain,
}: ResumeFollowUpDialogProps) {
  const [submitting, setSubmitting] = useState(false);
  const alreadyDone = subject.alreadyDone === true;
  const followUpIsUnreadable = followUp.state === 'saved' && followUp.pinLocked;
  const errorRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (error) errorRef.current?.scrollIntoView?.({ block: 'nearest' });
  }, [error]);

  const tryAgain = async () => {
    setSubmitting(true);
    await onTryAgain();
    setSubmitting(false);
  };

  return (
    <Dialog
      open
      onClose={onClose}
      dismissible={!submitting}
      closeOnBackdropClick={false}
      size="lg"
      className="finish-task-dialog"
      title={alreadyDone ? `Add a follow-up to “${subject.title}”` : `Finish “${subject.title}”?`}
      onSubmit={(event) => {
        event.preventDefault();
        if (!submitting) void tryAgain();
      }}
      actions={(
        <>
          {!followUpIsUnreadable && (
            <FollowUpCountsLine
              copiedCount={request.carried_items.length}
              newCount={request.new_items.length}
              leftBehindCount={leftBehindItems.length}
            />
          )}
          {followUp.state === 'saved' && (
            <button type="button" className="btn btn--ghost" onClick={() => onOpenFollowUp(followUp.noteId)} disabled={submitting}>
              Open follow-up
            </button>
          )}
          <button type="button" className="btn" onClick={onClose} disabled={submitting}>
            {alreadyDone ? 'Cancel' : 'Keep active'}
          </button>
          <button type="submit" className="btn btn--primary" disabled={submitting}>
            {submitting ? 'Finishing…' : alreadyDone ? 'Link this follow-up' : 'Finish with this follow-up'}
          </button>
        </>
      )}
    >
      {error && (
        <div ref={errorRef}>
          <DescribedErrorMessage
            className="finish-task-dialog__error"
            prefix={alreadyDone ? 'The follow-up was not linked: ' : 'The task is still open: '}
            error={error}
          />
        </div>
      )}
      <p className="finish-task-dialog__lead">
        {followUp.state === 'saved'
          ? 'The follow-up is already saved, but this task does not record it yet. Finishing uses that same follow-up, so there will be only one.'
          : 'The follow-up may already be saved; it could not be checked. Trying again uses the same one, so there will be only one.'}
      </p>
      {followUp.state === 'saved' && (
        <p className="finish-task-dialog__hint">
          To change its items, open it. If you do not want it, move it to the Trash, then finish this task.
        </p>
      )}
      {followUpIsUnreadable ? (
        <p className="finish-task-dialog__hint">The follow-up is locked, so its items are not shown.</p>
      ) : (
        <>
          <section className="finish-task-dialog__saved-follow-up" aria-label="Saved follow-up">
            <p className="finish-task-dialog__saved-title">{request.follow_up_title || 'Untitled task'}</p>
            <ul className="finish-task-dialog__left-behind">
              {[...request.carried_items, ...request.new_items].map((item, index) => (
                <li key={index}>{shownChecklistItemText(item)}</li>
              ))}
            </ul>
          </section>
          <FinishTaskOutcome
            alreadyDone={alreadyDone}
            leftBehindItems={leftBehindItems}
            categories={request.categories}
          />
        </>
      )}
    </Dialog>
  );
}
