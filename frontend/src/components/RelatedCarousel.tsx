// A horizontal strip of notes related to a focused note, by embedding similarity. The Rust side
// orders by a category-upweighted score but the cards show the raw cosine, so a shared category
// never inflates the "% similar". Reused in the editor and the search view. A card opens a peek
// rather than the note, so a glance at a related note does not lose the writer's place. Its bar also
// holds the collected notes button, and stays for it when there is nothing related.

import { useState } from 'react';
import { CollectToggle } from '../collected/CollectToggle';
import { CollectedNotesBar, CollectedNotesButton } from '../collected/CollectedNotesButton';
import { displayTitle } from '../lib/utils';
import type { SecondaryLoadQueue } from '../editor/useDeferredNoteSecondaryLoads';
import { NotePeek } from './NotePeek';
import { useRelatedNotes } from './useRelatedNotes';
import './RelatedCarousel.css';

interface Props {
  noteId: string;
  collapsed?: boolean;
  onCollapsedChange?: (collapsed: boolean) => void;
  /** The editor's deferred-load queue: `null` waits for it, omitted fetches at once. */
  secondaryLoadQueue?: SecondaryLoadQueue | null;
  /** Tucked away without unmounting, so the list is not refetched and an open peek survives. */
  hidden?: boolean;
}

export function RelatedCarousel({ noteId, collapsed, onCollapsedChange, secondaryLoadQueue, hidden = false }: Props) {
  const [peekedNote, setPeekedNote] = useState<{ noteId: string; title: string } | null>(null);
  const { loading, related } = useRelatedNotes(noteId, secondaryLoadQueue);
  // Starts as the one-line bar at every width: related notes are a detour, not part of the note.
  const [internalCollapsed, setInternalCollapsed] = useState(true);
  const isCollapsed = collapsed ?? internalCollapsed;

  const setCollapsedState = (nextCollapsed: boolean) => {
    if (onCollapsedChange) onCollapsedChange(nextCollapsed);
    else setInternalCollapsed(nextCollapsed);
  };

  if (loading) {
    return <div className="rc-state rc-bar" hidden={hidden}><span>Finding related notes…</span><CollectedNotesButton /></div>;
  }
  if (related.length === 0) return <CollectedNotesBar hidden={hidden} />;

  return (<>
    <div className="rc-root" hidden={hidden}>
      <div className="rc-bar">
        <button
          className="rc-label btn btn--ghost btn--sm rc-toggle"
          onClick={() => setCollapsedState(!isCollapsed)}
          title={isCollapsed ? 'Show related notes' : 'Hide related notes'}
        >
          <span className="rc-chevron">{isCollapsed ? '▸' : '▾'}</span>
          Related notes ({related.length})
        </button>
        <CollectedNotesButton />
      </div>
      {!isCollapsed && (
        <div className="rc-track">
          {related.map((r) => (
            <div key={r.note_id} className="rc-card-slot">
              <button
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
              <CollectToggle
                className="rc-card-collect"
                request={{ noteId: r.note_id, origin: 'related' }}
                subject={displayTitle(r.title, r.summary)}
              />
            </div>
          ))}
        </div>
      )}
    </div>
    {peekedNote && (
      <NotePeek noteId={peekedNote.noteId} fallbackTitle={peekedNote.title} onClose={() => setPeekedNote(null)} />
    )}
  </>);
}
