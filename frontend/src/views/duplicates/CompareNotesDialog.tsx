// Any two notes side by side, over the view they were chosen in: that view stays mounted behind
// the dialog, so closing returns to the same group, selection and scroll position. From here the
// writer can save a question about the two, link them, or preview a merge as a separate, explicit
// step. What differs is named above the bodies and marked in them.
// Opening a title peeks at the note, so a look at its context does not leave either.

import { useCallback, useEffect, useRef, useState } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { Dialog } from '../../components/Dialog';
import { NotePeek } from '../../components/NotePeek';
import { useDiscardGuardedClose } from '../../components/useDiscardGuardedClose';
import { isMergeableNote } from '../../editor/lockedDraft';
import { describeError, type DescribedError } from '../../lib/describeError';
import type { MergeNotesRequest, MergeNotesResult, NoteDto } from '../../types';
import { QuestionForReviewFields } from '../open-questions/QuestionForReviewFields';
import { openQuestionsMayHaveChanged, unresolvedQuestionsAboutPair, useOpenQuestions } from '../open-questions/useOpenQuestions';
import { DISCARD_QUESTION_MESSAGE, useQuestionForReview } from '../open-questions/useQuestionForReview';
import { api } from '../../lib/api';
import { showToast } from '../../lib/toastStore';
import { ComparedNoteSides } from './ComparedNoteSides';
import { loadComparedNotes, mergeTargetOf, type ComparedNotes, type ComparisonTarget } from './comparedNotes';
import { DraftWithAiButton } from './DraftWithAiButton';
import { noteTitleOf } from './duplicateReviewQueue';
import { MergePreviewDialog } from './MergePreviewDialog';
import { mostTellingDifference, wordingRelationIsWorthStating } from './wordingRelation';
import { WordingRelationText } from './WordingRelationText';
import './DuplicateReview.css';

type ComparisonLoad =
  | { status: 'loading' }
  | { status: 'loaded'; compared: ComparedNotes }
  | { status: 'failed'; error: DescribedError };

/** The target is fixed while the dialog is open: the host remounts it for another pair. */
function useComparisonLoad(target: ComparisonTarget) {
  const targetRef = useRef(target);
  const [load, setLoad] = useState<ComparisonLoad>({ status: 'loading' });
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let cancelled = false;
    setLoad({ status: 'loading' });
    loadComparedNotes(targetRef.current)
      .then((compared) => { if (!cancelled) setLoad({ status: 'loaded', compared }); })
      .catch((error) => { if (!cancelled) setLoad({ status: 'failed', error: describeError(error) }); });
    return () => { cancelled = true; };
  }, [attempt]);
  return { load, retry: useCallback(() => setAttempt((count) => count + 1), []) };
}

function mergeRequestFor(compared: ComparedNotes): MergeNotesRequest {
  const target = mergeTargetOf(compared).note;
  const source = target.id === compared.first.note.id ? compared.second.note : compared.first.note;
  return { target_note_id: target.id, source_note_ids: [source.id] };
}

export function CompareNotesDialog({ target, onLinked, onMerged, onClose }: {
  target: ComparisonTarget;
  /** A "See also" link was written into one of the notes; the dialog stays open. */
  onLinked?: () => void;
  /** The merge was committed; the dialog closes itself afterwards. */
  onMerged: (result: MergeNotesResult) => void;
  onClose: () => void;
}) {
  const { load, retry } = useComparisonLoad(target);
  const compared = load.status === 'loaded' ? load.compared : null;
  const question = useQuestionForReview(compared);
  const { questions } = useOpenQuestions();
  const [peekedNote, setPeekedNote] = useState<NoteDto | null>(null);
  const [mergeRequest, setMergeRequest] = useState<MergeNotesRequest | null>(null);
  const mergedRef = useRef(false);
  const [linkState, setLinkState] = useState<'unlinked' | 'linking' | 'linked'>('unlinked');
  const [linkError, setLinkError] = useState<DescribedError | null>(null);

  const linkNotes = async () => {
    if (!compared) return;
    const { target_note_id: toId, source_note_ids: [fromId] } = mergeRequestFor(compared);
    setLinkState('linking');
    setLinkError(null);
    try {
      const linked = await api.linkDuplicatePair(fromId, toId);
      setLinkState('linked');
      showToast({ kind: 'success', message: `Linked from “${noteTitleOf(linked)}”. Both notes stay.` });
      onLinked?.();
    } catch (error) {
      setLinkState('unlinked');
      setLinkError(describeError(error));
    }
  };

  const requestClose = useDiscardGuardedClose({
    hasUnsavedInput: question.hasUnsavedText,
    onClose: () => { question.discard(); onClose(); },
    discardMessage: DISCARD_QUESTION_MESSAGE,
  });
  const saveAndClose = async () => { if (await question.save()) onClose(); };

  if (mergeRequest && compared) {
    return (
      <MergePreviewDialog
        request={mergeRequest}
        notes={[compared.first.note, compared.second.note]}
        onCommitted={(result) => {
          mergedRef.current = true;
          // The pair no longer exists, so a question about it cannot be saved.
          question.discard();
          openQuestionsMayHaveChanged();
          onMerged(result);
        }}
        // Cancelled: back to the comparison, with any typed question as it was.
        onClose={() => (mergedRef.current ? onClose() : setMergeRequest(null))}
        renderBodyActions={(controls) => <DraftWithAiButton controls={controls} />}
      />
    );
  }

  const bothMergeable = compared !== null && isMergeableNote(compared.first.note) && isMergeableNote(compared.second.note);
  return (
    <Dialog
      open
      onClose={requestClose}
      dismissible={!question.saving}
      title="Compare notes"
      size="lg"
      sheet
      className="compare-notes-dialog"
      actions={<>
        <button type="button" className="btn btn--ghost" disabled={question.saving} onClick={requestClose}>Close</button>
        <button
          type="button"
          className="btn"
          disabled={!bothMergeable || question.saving}
          title={compared && !bothMergeable ? 'A locked note cannot be merged' : undefined}
          onClick={() => { if (compared) setMergeRequest(mergeRequestFor(compared)); }}
        >
          Preview merge…
        </button>
        <button
          type="button"
          className="btn"
          disabled={!bothMergeable || question.saving || linkState !== 'unlinked'}
          title="Add a “See also” link between the two notes"
          onClick={() => void linkNotes()}
        >
          {linkState === 'linked' ? 'Linked' : 'Link notes'}
        </button>
        <button type="button" className="btn btn--primary" disabled={!question.canSave} onClick={() => void saveAndClose()}>
          Flag for review
        </button>
      </>}
    >
      {load.status === 'loading' && <p className="dr-state" role="status">Loading…</p>}
      {load.status === 'failed' && (
        <div className="dr-state">
          <DescribedErrorMessage error={load.error} prefix="Could not load the comparison: " />
          <button type="button" className="btn" onClick={retry}>Retry</button>
        </div>
      )}
      {compared && <>
        {compared.passagesError && (
          <p className="dr-passages-error">Matched passages unavailable: {compared.passagesError}</p>
        )}
        {compared.wording && wordingRelationIsWorthStating(compared.wording) && (
          <p className="dr-relation">
            <strong className="dr-relation__wording">
              <WordingRelationText relation={compared.wording.relation} difference={mostTellingDifference(compared.wording)} />
            </strong>
          </p>
        )}
        <ComparedNoteSides sides={[compared.first, compared.second]} onTitleClick={setPeekedNote} />
        {linkError && <DescribedErrorMessage error={linkError} prefix="The notes were not linked: " />}
        <QuestionForReviewFields
          question={question}
          alreadyAsked={unresolvedQuestionsAboutPair(questions, compared.first.note.id, compared.second.note.id)}
        />
      </>}
      {peekedNote && (
        <NotePeek
          noteId={peekedNote.id}
          fallbackTitle={noteTitleOf(peekedNote)}
          contextLabel="Compared note"
          onClose={() => setPeekedNote(null)}
        />
      )}
    </Dialog>
  );
}
