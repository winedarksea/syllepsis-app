// A horizontal strip of notes related to a focused note, by embedding similarity. The Rust side
// orders by a category-upweighted score but the cards show the raw cosine, so a shared category
// never inflates the "% similar". Reused in the editor and the search view.

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { displayTitle } from '../lib/utils';
import { useStore } from '../lib/store';
import type { RelatedNote } from '../types';
import './RelatedCarousel.css';

interface Props {
  noteId: string;
  collapsed?: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
}

export function RelatedCarousel({ noteId, collapsed, onCollapsedChange }: Props) {
  const { openEditor } = useStore();
  const [related, setRelated] = useState<RelatedNote[]>([]);
  const [loadedForNoteId, setLoadedForNoteId] = useState<string | null>(null);
  const [internalCollapsed, setInternalCollapsed] = useState(() =>
    typeof window !== 'undefined' && !!window.matchMedia?.('(max-width: 720px)').matches,
  );
  const isCollapsed = collapsed ?? internalCollapsed;

  const loading = loadedForNoteId !== noteId;
  const setCollapsedState = (nextCollapsed: boolean) => {
    if (onCollapsedChange) onCollapsedChange(nextCollapsed);
    else setInternalCollapsed(nextCollapsed);
  };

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
  }, [noteId]);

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
