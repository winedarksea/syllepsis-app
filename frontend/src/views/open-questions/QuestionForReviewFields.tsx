// The "Question for review" panel under a comparison: unresolved questions already asked about
// these two notes, the new question, and which section of each note it points to.

import { useId, type RefObject } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import type { OpenQuestion } from '../../types';
import { noteTitleOf } from '../duplicates/duplicateReviewQueue';
import { QUESTION_TEXT_MAX_CHARS, type QuestionForReview } from './useQuestionForReview';
import './OpenQuestions.css';

const QUESTION_INPUT_ROWS = 2;

export const FLAGGING_CHANGES_NOTHING_NOTE = 'Both notes stay as they are, and the book order does not change.';

export function QuestionForReviewFields({ question, alreadyAsked, inputRef }: {
  question: QuestionForReview;
  alreadyAsked: readonly OpenQuestion[];
  inputRef?: RefObject<HTMLTextAreaElement | null>;
}) {
  const inputId = useId();
  return (
    <section className="question-for-review" aria-label="Question for review">
      {alreadyAsked.length > 0 && (
        <ul className="question-for-review__asked" aria-label="Already asked about these notes">
          {alreadyAsked.map((asked) => <li key={asked.id}>{asked.text}</li>)}
        </ul>
      )}
      {question.blockedReason ? (
        <p className="question-for-review__hint">{question.blockedReason}</p>
      ) : (
        <>
          <label className="question-for-review__label" htmlFor={inputId}>
            {alreadyAsked.length > 0 ? 'Another question for review' : 'Question for review'}
          </label>
          <textarea
            id={inputId}
            ref={inputRef}
            className="question-for-review__input"
            rows={QUESTION_INPUT_ROWS}
            maxLength={QUESTION_TEXT_MAX_CHARS}
            value={question.text}
            placeholder="What do these notes disagree about?"
            disabled={question.saving}
            onChange={(event) => question.setText(event.target.value)}
          />
          {question.sectionChoices.some((choice) => choice.sections.length > 0) && (
            <div className="question-for-review__sections">
              {question.sectionChoices.filter((choice) => choice.sections.length > 0).map((choice) => (
                <label key={choice.note.id} className="question-for-review__section">
                  <span>Section in {noteTitleOf(choice.note)}</span>
                  <select
                    value={choice.chosenSlug}
                    disabled={question.saving}
                    onChange={(event) => choice.choose(event.target.value)}
                  >
                    <option value="">Whole note</option>
                    {choice.sections.map((section) => (
                      <option key={section.slug} value={section.slug}>{section.text}</option>
                    ))}
                  </select>
                </label>
              ))}
            </div>
          )}
          <p className="question-for-review__hint">{FLAGGING_CHANGES_NOTHING_NOTE}</p>
        </>
      )}
      {question.error && <DescribedErrorMessage error={question.error} prefix="Could not save the question: " />}
    </section>
  );
}
