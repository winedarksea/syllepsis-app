// One review-queue pair: how the two notes overlap, the paired comparison and the pair's actions.
// Narrow widths show matched excerpts instead (DuplicatePairExcerpts), with the full note a peek away.

import { useEffect, useRef, useState } from 'react';
import { bookPositionLabel } from '../../editor/overlapBannerText';
import type { DuplicateReviewPair, NoteDto, OpenQuestion } from '../../types';
import { NotePeek } from '../../components/NotePeek';
import { FlagForReviewDialog } from '../open-questions/FlagForReviewDialog';
import { unresolvedQuestionsAboutPair, unresolvedQuestionsText } from '../open-questions/useOpenQuestions';
import { ComparedNoteSides } from './ComparedNoteSides';
import { loadComparedNotes, type ComparedNotes } from './comparedNotes';
import { DuplicatePairActions } from './DuplicatePairActions';
import { DuplicatePairExcerpts } from './DuplicatePairExcerpts';
import { noteTitleOf } from './duplicateReviewQueue';
import { mostTellingDifference, wordingRelationIsWorthStating } from './wordingRelation';
import { WordingRelationText } from './WordingRelationText';

/** Core already read both positions for the pair; the overlap query has them only on a match. */
async function loadPair(pair: DuplicateReviewPair): Promise<ComparedNotes> {
  const compared = await loadComparedNotes({ firstNoteId: pair.a_id, secondNoteId: pair.b_id });
  return {
    ...compared,
    first: { ...compared.first, positionLabel: bookPositionLabel(pair.a_position) },
    second: { ...compared.second, positionLabel: bookPositionLabel(pair.b_position) },
  };
}

function relationLabel(pair: DuplicateReviewPair, aTitle: string, bTitle: string): string {
  if (pair.kind === 'near_duplicate') return `Near-duplicates, ${Math.round(pair.similarity * 100)}% similar`;
  const percent = `${Math.round(pair.score * 100)}%`;
  if (pair.direction === 'a_in_b') return `${percent} of “${aTitle}” appears in “${bTitle}”`;
  if (pair.direction === 'b_in_a') return `${percent} of “${bTitle}” appears in “${aTitle}”`;
  return `Each holds most of the other (${percent})`;
}

export function DuplicatePairCard({
  pair,
  busy,
  compact,
  questions,
  onShowQuestions,
  onOpenNote,
  onLoaded,
  onMerge,
  onLink,
  onKeepBoth,
  onSkip,
}: {
  pair: DuplicateReviewPair;
  /** True while an action on this pair runs. */
  busy: boolean;
  /** Narrow widths: matched excerpts in one scroll area instead of two full bodies. */
  compact: boolean;
  /** The book's questions; the card shows how many unresolved ones are about this pair. */
  questions: readonly OpenQuestion[];
  onShowQuestions: () => void;
  onOpenNote: (noteId: string) => void;
  /** Called with both notes once loaded (the queue's keyboard Merge needs them). */
  onLoaded?: (notes: NoteDto[]) => void;
  /** Receives both loaded notes, for labelling the merge preview. */
  onMerge: (notes: NoteDto[]) => void;
  onLink: () => void;
  onKeepBoth: () => void;
  onSkip: () => void;
}) {
  const [loaded, setLoaded] = useState<ComparedNotes | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [peekedNote, setPeekedNote] = useState<NoteDto | null>(null);
  const [flagging, setFlagging] = useState(false);

  // Held in a ref so a new callback identity each render does not reload the pair.
  const onLoadedRef = useRef(onLoaded);
  useEffect(() => { onLoadedRef.current = onLoaded; }, [onLoaded]);

  useEffect(() => {
    let cancelled = false;
    setLoaded(null);
    setLoadError(null);
    loadPair(pair)
      .then((result) => {
        if (cancelled) return;
        setLoaded(result);
        onLoadedRef.current?.([result.first.note, result.second.note]);
      })
      .catch((error) => { if (!cancelled) setLoadError(String(error)); });
    return () => { cancelled = true; };
  }, [pair, loadAttempt]);

  if (loadError) {
    return (
      <div className="dr-card dr-state dr-error">
        <p>Could not load this pair: {loadError}</p>
        <button type="button" className="btn" onClick={() => setLoadAttempt((attempt) => attempt + 1)}>Retry</button>
      </div>
    );
  }
  if (!loaded) return <div className="dr-card dr-state">Loading…</div>;

  const aNote = loaded.first.note;
  const bNote = loaded.second.note;
  const linkTarget = pair.link_from_id === pair.a_id ? bNote : aNote;
  const linkSource = pair.link_from_id === pair.a_id ? aNote : bNote;
  const mergeTarget = pair.merge_target_id === pair.a_id ? aNote : bNote;
  const sides = [loaded.first, loaded.second];
  const askedAboutPair = unresolvedQuestionsAboutPair(questions, pair.a_id, pair.b_id);

  return (
    <article className={`dr-card${compact ? ' dr-card--compact' : ''}`} aria-label="Duplicate pair">
      <p className="dr-relation">
        {loaded.wording && wordingRelationIsWorthStating(loaded.wording) && (
          <strong className="dr-relation__wording">
            <WordingRelationText relation={loaded.wording.relation} difference={mostTellingDifference(loaded.wording)} />
          </strong>
        )}
        <span>{relationLabel(pair, noteTitleOf(aNote), noteTitleOf(bNote))}</span>
      </p>
      {askedAboutPair.length > 0 && (
        <p className="dr-relation">
          <button type="button" className="btn btn--sm" onClick={onShowQuestions}>
            {unresolvedQuestionsText(askedAboutPair.length)} about this pair
          </button>
        </p>
      )}
      {loaded.passagesError && (
        <p className="dr-passages-error">Matched passages unavailable: {loaded.passagesError}</p>
      )}
      {compact ? (
        <DuplicatePairExcerpts sides={sides} onShowContext={setPeekedNote} />
      ) : (
        <ComparedNoteSides sides={sides} onTitleClick={(note) => onOpenNote(note.id)} />
      )}
      <DuplicatePairActions
        busy={busy}
        notesDisagree={loaded.wording?.relation === 'different_values'}
        mergeHint={`Merge into “${noteTitleOf(mergeTarget)}”`}
        linkHint={`Add “See also: ${noteTitleOf(linkTarget)}” to “${noteTitleOf(linkSource)}”`}
        onMerge={() => onMerge([aNote, bNote])}
        onFlagForReview={() => setFlagging(true)}
        onLink={onLink}
        onKeepBoth={onKeepBoth}
        onSkip={onSkip}
      />
      {flagging && (
        <FlagForReviewDialog compared={loaded} alreadyAsked={askedAboutPair} onClose={() => setFlagging(false)} />
      )}
      {peekedNote && (
        <NotePeek
          noteId={peekedNote.id}
          fallbackTitle={noteTitleOf(peekedNote)}
          contextLabel="Duplicate review"
          onClose={() => setPeekedNote(null)}
        />
      )}
    </article>
  );
}
