// One review-queue pair side by side: each note's title, chapter path and body, with the passages
// the overlap query matched marked in both. The bodies come through the normal get_note path; the
// overlap result carries only byte ranges for the other note, resolved here against its body.

import { useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { bookPositionLabel } from '../../editor/overlapBannerText';
import type { DuplicateReviewPair, NoteDto } from '../../types';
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

function titleOf(note: NoteDto): string {
  return note.title || '(untitled)';
}

export function DuplicatePairCard({
  pair,
  busy,
  onOpenNote,
  onLoaded,
  onMerge,
  onLink,
  onDismiss,
}: {
  pair: DuplicateReviewPair;
  /** True while an action on this pair runs. */
  busy: boolean;
  onOpenNote: (noteId: string) => void;
  /** Called with both notes once loaded (the queue's keyboard Merge needs them). */
  onLoaded?: (notes: NoteDto[]) => void;
  /** Receives both loaded notes, for labelling the merge preview. */
  onMerge: (notes: NoteDto[]) => void;
  onLink: () => void;
  onDismiss: () => void;
}) {
  const [loaded, setLoaded] = useState<LoadedPair | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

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
  }, [pair]);

  if (loadError) return <div className="dr-card dr-state dr-error">Could not load this pair: {loadError}</div>;
  if (!loaded) return <div className="dr-card dr-state">Loading…</div>;

  const linkTarget = pair.link_from_id === pair.a_id ? loaded.bNote : loaded.aNote;
  const linkSource = pair.link_from_id === pair.a_id ? loaded.aNote : loaded.bNote;
  const mergeTarget = pair.merge_target_id === pair.a_id ? loaded.aNote : loaded.bNote;
  const sides = [
    { note: loaded.aNote, position: pair.a_position, passages: loaded.aPassages },
    { note: loaded.bNote, position: pair.b_position, passages: loaded.bPassages },
  ];

  return (
    <article className="dr-card" aria-label="Duplicate pair">
      <p className="dr-relation">{relationLabel(pair, titleOf(loaded.aNote), titleOf(loaded.bNote))}</p>
      {loaded.passagesError && (
        <p className="dr-passages-error">Matched passages unavailable: {loaded.passagesError}</p>
      )}
      <div className="dr-sides">
        {sides.map(({ note, position, passages }) => (
          <section key={note.id} className="dr-side">
            <header className="dr-side-header">
              <button type="button" className="dr-note-link" onClick={() => onOpenNote(note.id)}>
                {titleOf(note)}
              </button>
              <span className="dr-chapter">{bookPositionLabel(position)}</span>
            </header>
            <PassageHighlight body={note.body} passages={passages} />
          </section>
        ))}
      </div>
      <div className="dr-actions">
        <button
          type="button"
          className="dr-action dr-action-primary"
          disabled={busy}
          onClick={() => onMerge([loaded.aNote, loaded.bNote])}
          title={`Merge into “${titleOf(mergeTarget)}” (m)`}
        >
          Merge…
        </button>
        <button
          type="button"
          className="dr-action"
          disabled={busy}
          onClick={onLink}
          title={`Add “See also: ${titleOf(linkTarget)}” to “${titleOf(linkSource)}” (l)`}
        >
          Link
        </button>
        <button type="button" className="dr-action" disabled={busy} onClick={onDismiss} title="Not duplicates (d)">
          Dismiss
        </button>
      </div>
    </article>
  );
}
