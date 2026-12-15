// Duplicate Review ▸ Questions: every question the writer flagged about two notes, unresolved
// first, resolved ones folded below. Core leaves out a question while either note is hidden,
// locked or trashed, so nothing here hints at one.

import { useState } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { EmptyState } from '../../components/EmptyState';
import type { MergeNotesResult, OpenQuestion } from '../../types';
import { CompareNotesDialog } from '../duplicates/CompareNotesDialog';
import { OpenQuestionCard } from './OpenQuestionCard';
import { questionIsUnresolved, type OpenQuestionsState } from './useOpenQuestions';
import './OpenQuestions.css';

export function OpenQuestionsPanel({ state, onRetry, onMerged }: {
  state: OpenQuestionsState;
  onRetry: () => void;
  onMerged: (result: MergeNotesResult) => void;
}) {
  const [comparedQuestion, setComparedQuestion] = useState<OpenQuestion | null>(null);
  if (!state.loaded) return <div className="dr-state" role="status">Loading questions…</div>;
  if (state.error) {
    return (
      <div className="dr-state">
        <DescribedErrorMessage error={state.error} prefix="Could not load the questions: " />
        <button type="button" className="btn" onClick={onRetry}>Retry</button>
      </div>
    );
  }
  const unresolved = state.questions.filter(questionIsUnresolved);
  const resolved = state.questions.filter((question) => !questionIsUnresolved(question));
  return (
    <div className="open-questions">
      {unresolved.length > 0 ? (
        <ul className="open-questions__list" aria-label="Unresolved questions">
          {unresolved.map((question) => (
            <OpenQuestionCard key={question.id} question={question} onCompare={setComparedQuestion} />
          ))}
        </ul>
      ) : (
        <EmptyState
          title="No unresolved questions"
          description="When two notes disagree, compare them and choose Flag for review. The question waits here until you settle it."
        />
      )}
      {resolved.length > 0 && (
        <details className="open-questions__resolved">
          <summary>Resolved ({resolved.length})</summary>
          <ul className="open-questions__list" aria-label="Resolved questions">
            {resolved.map((question) => (
              <OpenQuestionCard key={question.id} question={question} onCompare={setComparedQuestion} />
            ))}
          </ul>
        </details>
      )}
      {comparedQuestion && (
        <CompareNotesDialog
          target={{
            kind: 'two_notes',
            firstNoteId: comparedQuestion.first.note_id,
            secondNoteId: comparedQuestion.second.note_id,
          }}
          onMerged={onMerged}
          onClose={() => setComparedQuestion(null)}
        />
      )}
    </div>
  );
}
