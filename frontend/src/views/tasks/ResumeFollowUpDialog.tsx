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
import { FollowUpPreview } from './FollowUpPreview';
import './FinishTaskDialog.css';

interface ResumeFollowUpDialogProps {
  subject: FinishTaskDialogSubject;
  request: FinishTaskWithFollowUpRequest;
  followUp: Exclude<AttemptedFollowUp, { state: 'absent' }>;
  completedCount: number;
  leftBehindCount: number;
  /** The last send's failure; null when an earlier attempt is being reopened. */
  error: DescribedError | null;
  onClose: () => void;
  onOpenFollowUp: (noteId: string) => void;
  /** Never throws: a failure comes back as a new `error`. */
  onTryAgain: () => Promise<void>;
}

export function ResumeFollowUpDialog({
  subject, request, followUp, completedCount, leftBehindCount, error, onClose, onOpenFollowUp, onTryAgain,
}: ResumeFollowUpDialogProps) {
  const [submitting, setSubmitting] = useState(false);
  const alreadyDone = subject.alreadyDone === true;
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
      {followUp.state === 'saved' && followUp.pinLocked ? (
        <p className="finish-task-dialog__hint">The follow-up is locked, so its items are not shown.</p>
      ) : (
        <FollowUpPreview
          originalTitle={subject.title}
          followUpTitle={request.follow_up_title}
          counts={{
            completed_count: completedCount, left_behind_count: leftBehindCount,
            carried_count: request.carried_items.length, new_count: request.new_items.length,
          }}
          items={[...request.carried_items, ...request.new_items]}
          categories={request.categories}
        />
      )}
    </Dialog>
  );
}
