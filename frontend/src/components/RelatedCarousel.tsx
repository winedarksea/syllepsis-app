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

// A bulk embedding pass emits one note-embedded event per note, and each refetch runs a full
// related-notes query, so refetches for other notes are spaced at least this far apart. The
// note's own embedding bypasses the spacing: its vector is what the query is about.
const RELATED_REFRESH_SPACING_MS = 2000;

interface Props {
  noteId: string;
  collapsed?: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
}

export function RelatedCarousel({ noteId, collapsed, onCollapsedChange }: Props) {
  const { openEditor, noteSavedRevision } = useStore();
  const [related, setRelated] = useState<RelatedNote[]>([]);
  const [loadedForNoteId, setLoadedForNoteId] = useState<string | null>(null);
  const [refreshRevision, setRefreshRevision] = useState(0);
  const lastRefreshAtMsRef = useRef(Number.NEGATIVE_INFINITY);
  const trailingRefreshTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [internalCollapsed, setInternalCollapsed] = useState(() =>
    typeof window !== 'undefined' && !!window.matchMedia?.('(max-width: 720px)').matches,
  );
  const isCollapsed = collapsed ?? internalCollapsed;

  const loading = loadedForNoteId !== noteId;
  const setCollapsedState = (nextCollapsed: boolean) => {
    if (onCollapsedChange) onCollapsedChange(nextCollapsed);
    else setInternalCollapsed(nextCollapsed);
  };

  const refreshNow = useCallback(() => {
    lastRefreshAtMsRef.current = Date.now();
    setRefreshRevision((revision) => revision + 1);
  }, []);

  const refreshThrottled = useCallback(() => {
    // A refresh is already queued; it will read the newest embeddings when it runs.
    if (trailingRefreshTimerRef.current !== null) return;
    const elapsedMs = Date.now() - lastRefreshAtMsRef.current;
    if (elapsedMs >= RELATED_REFRESH_SPACING_MS) {
      refreshNow();
      return;
    }
    trailingRefreshTimerRef.current = setTimeout(() => {
      trailingRefreshTimerRef.current = null;
      refreshNow();
    }, RELATED_REFRESH_SPACING_MS - elapsedMs);
  }, [refreshNow]);

  useEffect(() => () => {
    if (trailingRefreshTimerRef.current !== null) clearTimeout(trailingRefreshTimerRef.current);
  }, []);

  useNoteEmbedded((embedded) => {
    if (embedded.note_id === noteId) refreshNow();
    else refreshThrottled();
  });

  // Refetches keep the current cards on screen; only a change of note shows the loading line.
  useEffect(() => {
    let cancelled = false;
    api.relatedNotes(noteId)
      .then((r) => {
        if (!cancelled) {
          setRelated(r);
          setLoadedForNoteId(noteId);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setRelated([]);
          setLoadedForNoteId(noteId);
        }
      });
    return () => { cancelled = true; };
  }, [noteId, refreshRevision, noteSavedRevision]);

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
