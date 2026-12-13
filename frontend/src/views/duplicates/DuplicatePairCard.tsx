// One review-queue pair side by side: each note's title, chapter path and body, with the passages
// the overlap query matched marked in both. The bodies come through the normal get_note path; the
// overlap result carries only byte ranges for the other note, resolved here against its body.
// Narrow widths show matched excerpts instead (DuplicatePairExcerpts), with the full note a peek away.

import { useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { bookPositionLabel } from '../../editor/overlapBannerText';
import type { DuplicateReviewPair, NoteDto } from '../../types';
import { NotePeek } from '../../components/NotePeek';
import { DuplicatePairActions } from './DuplicatePairActions';
import { DuplicatePairExcerpts, type ComparedSide } from './DuplicatePairExcerpts';
import { noteTitleOf } from './duplicateReviewQueue';
import { PassageHighlight } from './PassageHighlight';
import type { HighlightedPassage } from './passageHighlightSegments';

interface LoadedPair {
  aNote: NoteDto;
  bNote: NoteDto;
  aPassages: HighlightedPassage[];
  bPassages: HighlightedPassage[];
  /** Set when the overlap query failed: the bodies still show, unmarked. */
  passagesError: string | null;
}

async function loadPair(pair: DuplicateReviewPair): Promise<LoadedPair> {
  const [aNote, bNote] = await Promise.all([api.getNote(pair.a_id), api.getNote(pair.b_id)]);
  try {
    const candidates = await api.overlapCandidates(pair.a_id);
    const matches = candidates.find((candidate) => candidate.note_id === pair.b_id)?.matches ?? [];
    return {
      aNote,
      bNote,
      aPassages: matches.map((match) => ({ range: match.ranges[0], expectedText: match.query_text })),
      bPassages: matches.map((match) => ({ range: match.ranges[1] })),
      passagesError: null,
    };
  } catch (error) {
    return { aNote, bNote, aPassages: [], bPassages: [], passagesError: String(error) };
  }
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
  onOpenNote: (noteId: string) => void;
  /** Called with both notes once loaded (the queue's keyboard Merge needs them). */
  onLoaded?: (notes: NoteDto[]) => void;
  /** Receives both loaded notes, for labelling the merge preview. */
  onMerge: (notes: NoteDto[]) => void;
  onLink: () => void;
  onKeepBoth: () => void;
  onSkip: () => void;
}) {
  const [loaded, setLoaded] = useState<LoadedPair | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const [peekedNote, setPeekedNote] = useState<NoteDto | null>(null);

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
        onLoadedRef.current?.([result.aNote, result.bNote]);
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

  const linkTarget = pair.link_from_id === pair.a_id ? loaded.bNote : loaded.aNote;
  const linkSource = pair.link_from_id === pair.a_id ? loaded.aNote : loaded.bNote;
  const mergeTarget = pair.merge_target_id === pair.a_id ? loaded.aNote : loaded.bNote;
  const sides: ComparedSide[] = [
    { note: loaded.aNote, position: pair.a_position, passages: loaded.aPassages },
    { note: loaded.bNote, position: pair.b_position, passages: loaded.bPassages },
  ];

  return (
    <article className={`dr-card${compact ? ' dr-card--compact' : ''}`} aria-label="Duplicate pair">
      <p className="dr-relation">{relationLabel(pair, noteTitleOf(loaded.aNote), noteTitleOf(loaded.bNote))}</p>
      {loaded.passagesError && (
        <p className="dr-passages-error">Matched passages unavailable: {loaded.passagesError}</p>
      )}
      {compact ? (
        <DuplicatePairExcerpts sides={sides} onShowContext={setPeekedNote} />
      ) : (
        <div className="dr-sides">
          {sides.map(({ note, position, passages }) => (
            <section key={note.id} className="dr-side">
              <header className="dr-side-header">
                <button type="button" className="dr-note-link" onClick={() => onOpenNote(note.id)}>
                  {noteTitleOf(note)}
                </button>
                <span className="dr-chapter">{bookPositionLabel(position)}</span>
              </header>
              <PassageHighlight body={note.body} passages={passages} />
            </section>
          ))}
        </div>
      )}
      <DuplicatePairActions
        busy={busy}
        mergeHint={`Merge into “${noteTitleOf(mergeTarget)}”`}
        linkHint={`Add “See also: ${noteTitleOf(linkTarget)}” to “${noteTitleOf(linkSource)}”`}
        onMerge={() => onMerge([loaded.aNote, loaded.bNote])}
        onLink={onLink}
        onKeepBoth={onKeepBoth}
        onSkip={onSkip}
      />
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
