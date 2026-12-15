// Duplicate Review's "Flag for review": the question on its own, since the pair it is about is
// already on screen behind it.

import { useRef } from 'react';
import { Dialog } from '../../components/Dialog';
import { useDiscardGuardedClose } from '../../components/useDiscardGuardedClose';
import type { OpenQuestion } from '../../types';
import type { ComparedNotes } from '../duplicates/comparedNotes';
import { noteTitleOf } from '../duplicates/duplicateReviewQueue';
import { QuestionForReviewFields } from './QuestionForReviewFields';
import { DISCARD_QUESTION_MESSAGE, useQuestionForReview } from './useQuestionForReview';

export function FlagForReviewDialog({ compared, alreadyAsked, onClose }: {
  compared: ComparedNotes;
  alreadyAsked: readonly OpenQuestion[];
  onClose: () => void;
}) {
  const question = useQuestionForReview(compared);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const requestClose = useDiscardGuardedClose({
    hasUnsavedInput: question.hasUnsavedText,
    onClose: () => { question.discard(); onClose(); },
    discardMessage: DISCARD_QUESTION_MESSAGE,
  });
  const saveAndClose = async () => { if (await question.save()) onClose(); };

  return (
    <Dialog
      open
      onClose={requestClose}
      dismissible={!question.saving}
      title="Flag for review"
      sheet
      initialFocusRef={inputRef}
      actions={<>
        <button type="button" className="btn btn--ghost" disabled={question.saving} onClick={requestClose}>Cancel</button>
        <button type="button" className="btn btn--primary" disabled={!question.canSave} onClick={() => void saveAndClose()}>
          Flag for review
        </button>
      </>}
    >
      <p className="question-for-review__hint">
        {noteTitleOf(compared.first.note)} · {noteTitleOf(compared.second.note)}
      </p>
      <QuestionForReviewFields question={question} alreadyAsked={alreadyAsked} inputRef={inputRef} />
    </Dialog>
  );
}
