// "Possibly already in the book": notes that repeat part of the open note, or that it repeats,
// from the backend overlap query. Refetched when the note's own embedding lands (passage vectors
// changed) and after saves (the lexical shingles follow the saved text), spaced like the related
// carousel because each query compares the note against the whole book.

import { useEffect, useMemo, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { EMBEDDING_VIEW_QUERY_SPACING_MS, useSpacedNoteRefresh } from '../lib/useSpacedNoteRefresh';
import type { OverlapCandidate } from '../types';
import { overlapBannerLine } from './overlapBannerText';
import {
  runNowOrQueued, SECONDARY_LOAD_PRIORITY, type SecondaryLoadQueue,
} from './useDeferredNoteSecondaryLoads';
import './OverlapBanner.css';

interface Props {
  noteId: string;
  /** The note body as last saved: match ranges point into the text the backend has. */
  savedBody: string;
  /** The editor's deferred-load queue: `null` waits for it, omitted fetches at once. */
  secondaryLoadQueue?: SecondaryLoadQueue | null;
}

interface OverlapState {
  forNoteId: string | null;
  candidates: OverlapCandidate[];
}

const NO_CANDIDATES: OverlapCandidate[] = [];

/** Identifies a candidate set, so a dismissal lasts until a different set of notes overlaps. */
function candidateSetSignature(candidates: OverlapCandidate[]): string {
  return candidates.map((candidate) => candidate.note_id).sort().join('|');
}

export function OverlapBanner({ noteId, savedBody, secondaryLoadQueue }: Props) {
  const openEditor = useStore((s) => s.openEditor);
  const [overlapState, setOverlapState] = useState<OverlapState>({ forNoteId: null, candidates: [] });
  // Session-only; persistent per-pair dismissals belong to the duplicate review queue.
  const [dismissedSignature, setDismissedSignature] = useState<string | null>(null);
  const { refreshRevision, recordQueryStarted } = useSpacedNoteRefresh({
    noteId,
    spacingMs: EMBEDDING_VIEW_QUERY_SPACING_MS,
    // Only this note's own embedding requeries: during a book-wide embedding pass every other
    // note's event would requery once per window. Other notes' changes show after the next save.
    refreshOnEmbedded: (embedded) => embedded.note_id === noteId,
  });

  useEffect(() => {
    if (secondaryLoadQueue === null) return;
    let cancelled = false;
    const fetchOverlap = () => api.overlapCandidates(noteId)
      .then((candidates) => {
        if (!cancelled) setOverlapState({ forNoteId: noteId, candidates });
      })
      .catch(() => {
        // A transient error keeps the last good result for this note; never shows another note's.
        if (!cancelled) {
          setOverlapState((previous) => (
            previous.forNoteId === noteId ? previous : { forNoteId: noteId, candidates: [] }
          ));
        }
      });
    const cancelQueuedLoad = runNowOrQueued(secondaryLoadQueue, SECONDARY_LOAD_PRIORITY.overlapCandidates, () => {
      recordQueryStarted();
      return fetchOverlap();
    });
    return () => {
      cancelled = true;
      cancelQueuedLoad();
    };
  }, [noteId, refreshRevision, recordQueryStarted, secondaryLoadQueue]);

  const candidates = overlapState.forNoteId === noteId ? overlapState.candidates : NO_CANDIDATES;
  // Mapping ranges re-encodes the body; recompute only when the result or saved text changes,
  // not on every keystroke that re-renders the editor.
  const lines = useMemo(
    () => candidates.map((candidate) => overlapBannerLine(candidate, savedBody)),
    [candidates, savedBody],
  );
  if (candidates.length === 0) return null;
  const signature = `${noteId}#${candidateSetSignature(candidates)}`;
  if (dismissedSignature === signature) return null;

  return (
    <div className="overlap-banner" role="status">
      <div className="overlap-banner-head">
        <span className="overlap-banner-title">Possibly already in the book</span>
        <button
          type="button"
          className="btn btn--sm overlap-banner-dismiss"
          onClick={() => setDismissedSignature(signature)}
          title="Hide until the overlapping notes change"
        >
          Dismiss
        </button>
      </div>
      <ul className="overlap-banner-list">
        {candidates.map((candidate, index) => {
          const line = lines[index];
          return (
            <li key={candidate.note_id} className="overlap-banner-line">
              {line.before}
              <button
                type="button"
                className="overlap-banner-link"
                onClick={() => openEditor(candidate.note_id)}
              >
                {candidate.title || '(untitled)'}
              </button>
              {line.after}
              <span className="overlap-banner-score" title="Share of one note found in the other">
                {Math.round(candidate.score * 100)}%
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
