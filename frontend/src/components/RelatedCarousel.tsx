// A horizontal strip of notes related to a focused note, by embedding similarity. The Rust side
// orders by a category-upweighted score but the cards show the raw cosine, so a shared category
// never inflates the "% similar". Reused in the editor and the search view.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../lib/api';
import { displayTitle } from '../lib/utils';
import { useStore } from '../lib/store';
import { useNoteEmbedded } from '../lib/useNoteEmbedded';
import type { RelatedNote } from '../types';
import './RelatedCarousel.css';

// Every refetch runs a full related-notes query. Triggers arrive in bursts (a bulk embedding pass,
// autosaves every few seconds), so queries are spaced at least this far apart. A trigger inside
// the window is queued for its end, which still lands within the spacing of the note's own embed.
const RELATED_QUERY_SPACING_MS = 2000;

interface Props {
  noteId: string;
  collapsed?: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
}

interface RelatedState {
  /** The note these notes were fetched for; the loading line shows until it matches. */
  forNoteId: string | null;
  notes: RelatedNote[];
}

export function RelatedCarousel({ noteId, collapsed, onCollapsedChange }: Props) {
  const { openEditor, noteSavedRevision } = useStore();
  const [relatedState, setRelatedState] = useState<RelatedState>({ forNoteId: null, notes: [] });
  const [refreshRevision, setRefreshRevision] = useState(0);
  const lastQueryAtMsRef = useRef(Number.NEGATIVE_INFINITY);
  const pendingRefreshTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const savedRevisionSeenRef = useRef(noteSavedRevision);
  const [internalCollapsed, setInternalCollapsed] = useState(() =>
    typeof window !== 'undefined' && !!window.matchMedia?.('(max-width: 720px)').matches,
  );
  const isCollapsed = collapsed ?? internalCollapsed;

  const related = relatedState.notes;
  const loading = relatedState.forNoteId !== noteId;
  const setCollapsedState = (nextCollapsed: boolean) => {
    if (onCollapsedChange) onCollapsedChange(nextCollapsed);
    else setInternalCollapsed(nextCollapsed);
  };

  const cancelPendingRefresh = useCallback(() => {
    if (pendingRefreshTimerRef.current === null) return;
    clearTimeout(pendingRefreshTimerRef.current);
    pendingRefreshTimerRef.current = null;
  }, []);

  const requestRelatedRefresh = useCallback(() => {
    // A refresh is already queued; it will read the newest embeddings and saved text when it runs.
    if (pendingRefreshTimerRef.current !== null) return;
    const elapsedMs = Date.now() - lastQueryAtMsRef.current;
    if (elapsedMs >= RELATED_QUERY_SPACING_MS) {
      setRefreshRevision((revision) => revision + 1);
      return;
    }
    pendingRefreshTimerRef.current = setTimeout(() => {
      pendingRefreshTimerRef.current = null;
      setRefreshRevision((revision) => revision + 1);
    }, RELATED_QUERY_SPACING_MS - elapsedMs);
  }, []);

  // A queued refresh belongs to the note it was requested for.
  useEffect(() => cancelPendingRefresh, [noteId, cancelPendingRefresh]);

  useNoteEmbedded(() => requestRelatedRefresh());

  // Skips the first value: the fetch below already covers mounting.
  useEffect(() => {
    if (savedRevisionSeenRef.current === noteSavedRevision) return;
    savedRevisionSeenRef.current = noteSavedRevision;
    requestRelatedRefresh();
  }, [noteSavedRevision, requestRelatedRefresh]);

  useEffect(() => {
    let cancelled = false;
    lastQueryAtMsRef.current = Date.now();
    api.relatedNotes(noteId)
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
    return () => { cancelled = true; };
  }, [noteId, refreshRevision]);

  if (loading) return <div className="rc-state">Finding related notes…</div>;
  if (related.length === 0) return null;

  return (
    <div className="rc-root">
      <button
        className="rc-label rc-toggle"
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
              onClick={() => openEditor(r.note_id)}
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
    </div>
  );
}
