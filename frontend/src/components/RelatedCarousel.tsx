// A horizontal strip of notes related to a focused note, by embedding similarity. The Rust side
// orders by a category-upweighted score but the cards show the raw cosine, so a shared category
// never inflates the "% similar". Reused in the editor and the search view. A card opens a peek
// rather than the note, so a glance at a related note does not lose the writer's place.

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { displayTitle } from '../lib/utils';
import { EMBEDDING_VIEW_QUERY_SPACING_MS, useSpacedNoteRefresh } from '../lib/useSpacedNoteRefresh';
import type { RelatedNote } from '../types';
import {
  runNowOrQueued, SECONDARY_LOAD_PRIORITY, type SecondaryLoadQueue,
} from '../editor/useDeferredNoteSecondaryLoads';
import { NotePeek } from './NotePeek';
import './RelatedCarousel.css';

interface Props {
  noteId: string;
  collapsed?: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
  /** The editor's deferred-load queue: `null` waits for it, omitted fetches at once. */
  secondaryLoadQueue?: SecondaryLoadQueue | null;
}

interface RelatedState {
  /** The note these notes were fetched for; the loading line shows until it matches. */
  forNoteId: string | null;
  notes: RelatedNote[];
}

export function RelatedCarousel({ noteId, collapsed, onCollapsedChange, secondaryLoadQueue }: Props) {
  const [peekedNote, setPeekedNote] = useState<{ noteId: string; title: string } | null>(null);
  const [relatedState, setRelatedState] = useState<RelatedState>({ forNoteId: null, notes: [] });
  const { refreshRevision, recordQueryStarted } = useSpacedNoteRefresh({
    noteId,
    spacingMs: EMBEDDING_VIEW_QUERY_SPACING_MS,
  });
  // Starts as the one-line bar at every width: related notes are a detour, not part of the note.
  const [internalCollapsed, setInternalCollapsed] = useState(true);
  const isCollapsed = collapsed ?? internalCollapsed;

  const related = relatedState.notes;
  const loading = relatedState.forNoteId !== noteId;
  const setCollapsedState = (nextCollapsed: boolean) => {
    if (onCollapsedChange) onCollapsedChange(nextCollapsed);
    else setInternalCollapsed(nextCollapsed);
  };

  useEffect(() => {
    if (secondaryLoadQueue === null) return;
    let cancelled = false;
    const fetchRelated = () => api.relatedNotes(noteId)
      .then((notes) => {
        if (!cancelled) setRelatedState({ forNoteId: noteId, notes });
      })
      .catch(() => {
        // A transient error keeps the cards from the last good query. Only a note with nothing
        // loaded yet falls back to an empty list.
        if (!cancelled) {
          setRelatedState((previous) => (
            previous.forNoteId === noteId ? previous : { forNoteId: noteId, notes: [] }
          ));
        }
      });
    const cancelQueuedLoad = runNowOrQueued(secondaryLoadQueue, SECONDARY_LOAD_PRIORITY.relatedNotes, () => {
      recordQueryStarted();
      return fetchRelated();
    });
    return () => {
      cancelled = true;
      cancelQueuedLoad();
    };
  }, [noteId, refreshRevision, recordQueryStarted, secondaryLoadQueue]);

  if (loading) return <div className="rc-state">Finding related notes…</div>;
  if (related.length === 0) return null;

  return (
    <div className="rc-root">
      <button
        className="rc-label btn btn--ghost btn--sm rc-toggle"
        onClick={() => setCollapsedState(!isCollapsed)}
        title={isCollapsed ? 'Show related notes' : 'Hide related notes'}
      >
        <span className="rc-chevron">{isCollapsed ? '▸' : '▾'}</span>
        Related notes ({related.length})
      </button>
      {!isCollapsed && (
        <div className="rc-track">
          {related.map((r) => (
            <button
              key={r.note_id}
              className="rc-card"
              onClick={() => setPeekedNote({ noteId: r.note_id, title: displayTitle(r.title, r.summary) })}
              title={`${Math.round(r.raw_similarity * 100)}% similar`}
            >
              <div className="rc-card-title">{displayTitle(r.title, r.summary)}</div>
              {r.summary && <div className="rc-card-summary">{r.summary}</div>}
              <div className="rc-card-foot">
                <span className="rc-sim">{Math.round(r.raw_similarity * 100)}%</span>
                {r.shares_category && <span className="rc-shared" title="Shares a category">#</span>}
              </div>
            </button>
          ))}
        </div>
      )}
      {peekedNote && (
        <NotePeek noteId={peekedNote.noteId} fallbackTitle={peekedNote.title} onClose={() => setPeekedNote(null)} />
      )}
    </div>
  );
}
