// One saved question: its text, links to both notes (to the section it names, when it names one),
// and Compare, Edit, Resolve or Reopen, and Delete. A note merged away since leads to the note it
// was merged into. A section that no longer exists opens its note at the top, and the editor says
// so (useNoteHeadingJump).

import { useState, type ReactNode } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import { describeError, type DescribedError } from '../../lib/describeError';
import { formatListDate } from '../../lib/formatDate';
import { requestNoteHeadingJump } from '../../lib/noteHeadingJump';
import { useStore } from '../../lib/store';
import type { OpenQuestion, OpenQuestionSide } from '../../types';
import { dropQuestionDraft, keepQuestionDraft, questionEditDraftKey, readQuestionDraft } from './questionDrafts';
import { openQuestionWrites, questionIsUnresolved } from './useOpenQuestions';
import { QUESTION_TEXT_MAX_CHARS } from './useQuestionForReview';

const EDIT_INPUT_ROWS = 3;

function openQuestionSide(side: OpenQuestionSide) {
  useStore.getState().openEditor(side.note_id, 'read');
  if (side.heading_slug) requestNoteHeadingJump(side.note_id, side.heading_slug);
}

/** The heading as its slug spells it: the question keeps no copy of the heading's own text. */
function sectionLabel(slug: string): string {
  return slug.replaceAll('-', ' ');
}

function QuestionSideLink({ side, mergedTogether = false }: { side: OpenQuestionSide; mergedTogether?: boolean }) {
  return (
    <li className="open-question__side">
      <button type="button" className="dr-note-link" onClick={() => openQuestionSide(side)}>
        {side.title}
        {side.heading_slug && ` › ${sectionLabel(side.heading_slug)}`}
      </button>
      {side.merged_from_note_id && !mergedTogether && (
        <span className="open-question__meta">The original note was merged into this one.</span>
      )}
    </li>
  );
}

function questionDatesText(question: OpenQuestion): string {
  const parts = [`Asked ${formatListDate(question.created_at) ?? ''}`.trim()];
  if (question.resolved_at) parts.push(`Resolved ${formatListDate(question.resolved_at) ?? ''}`.trim());
  return parts.join(' · ');
}

export function OpenQuestionCard({ question, onCompare }: {
  question: OpenQuestion;
  onCompare: (question: OpenQuestion) => void;
}) {
  const draftKey = questionEditDraftKey(question.id);
  const noteIds = [question.first.note_id, question.second.note_id];
  // An edit left half-way (a note was opened from here) comes back as it was.
  const [editedText, setEditedText] = useState<string | null>(() => readQuestionDraft(draftKey));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<DescribedError | null>(null);
  const unresolved = questionIsUnresolved(question);
  const mergedTogether = question.first.note_id === question.second.note_id;

  const changeEditedText = (text: string) => {
    setEditedText(text);
    keepQuestionDraft(draftKey, text, noteIds);
  };
  const stopEditing = () => {
    setEditedText(null);
    dropQuestionDraft(draftKey);
  };
  const run = async (write: () => Promise<unknown>, onDone?: () => void) => {
    setBusy(true);
    setError(null);
    try {
      await write();
      onDone?.();
    } catch (writeError) {
      setError(describeError(writeError));
    } finally {
      setBusy(false);
    }
  };
  const deleteAfterConfirming = async () => {
    const confirmed = await requestConfirmation({
      message: 'Delete this question? Both notes are kept.',
      confirmLabel: 'Delete question',
      destructive: true,
    });
    if (confirmed) await run(() => openQuestionWrites.remove(question.id), () => dropQuestionDraft(draftKey));
  };

  let actions: ReactNode;
  if (editedText !== null) {
    actions = <>
      <button
        type="button"
        className="btn btn--sm btn--primary"
        disabled={busy || !editedText.trim()}
        onClick={() => void run(() => openQuestionWrites.updateText(question.id, editedText), stopEditing)}
      >
        Save question
      </button>
      <button type="button" className="btn btn--sm btn--ghost" disabled={busy} onClick={stopEditing}>Cancel</button>
    </>;
  } else {
    actions = <>
      {!mergedTogether && (
        <button type="button" className="btn btn--sm" disabled={busy} onClick={() => onCompare(question)}>Compare</button>
      )}
      {unresolved ? (
        <button type="button" className="btn btn--sm" disabled={busy} onClick={() => void run(() => openQuestionWrites.resolve(question.id))}>
          Resolve
        </button>
      ) : (
        <button type="button" className="btn btn--sm" disabled={busy} onClick={() => void run(() => openQuestionWrites.reopen(question.id))}>
          Reopen
        </button>
      )}
      <button type="button" className="btn btn--sm btn--ghost" disabled={busy} onClick={() => changeEditedText(question.text)}>Edit</button>
      <button type="button" className="btn btn--sm btn--ghost" disabled={busy} onClick={() => void deleteAfterConfirming()}>Delete</button>
    </>;
  }

  return (
    <li className="open-question" aria-label={question.text}>
      {editedText === null ? (
        <p className="open-question__text">{question.text}</p>
      ) : (
        <textarea
          className="question-for-review__input"
          aria-label="Question text"
          rows={EDIT_INPUT_ROWS}
          maxLength={QUESTION_TEXT_MAX_CHARS}
          value={editedText}
          disabled={busy}
          autoFocus
          onChange={(event) => changeEditedText(event.target.value)}
        />
      )}
      <ul className="open-question__sides" aria-label="Notes in question">
        <QuestionSideLink side={question.first} mergedTogether={mergedTogether} />
        {!mergedTogether && <QuestionSideLink side={question.second} />}
      </ul>
      {mergedTogether && <p className="open-question__meta">The two notes were merged into this one.</p>}
      <p className="open-question__meta">{questionDatesText(question)}</p>
      <div className="open-question__actions">{actions}</div>
      {error && <DescribedErrorMessage error={error} prefix="Could not change the question: " />}
    </li>
  );
}
