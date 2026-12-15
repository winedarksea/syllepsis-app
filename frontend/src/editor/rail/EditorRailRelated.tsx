// The rail's Related list: notes near this one, each with the reason it is listed (a shared
// category or similar meaning). A row opens a peek, so a glance does not lose the writer's place, and
// can be collected; the collected notes button follows the list.

import { CollectToggle } from '../../collected/CollectToggle';
import { CollectedNotesButton } from '../../collected/CollectedNotesButton';
import { useRelatedNotes } from '../../components/useRelatedNotes';
import { displayTitle } from '../../lib/utils';
import type { SecondaryLoadQueue } from '../useDeferredNoteSecondaryLoads';
import { EditorRailSection } from './EditorRailSection';
import type { RailPeekRequest } from './railPeekRequest';
import { relatedNoteReason } from './relatedNoteReason';

interface Props {
  noteId: string;
  noteCategories: readonly string[];
  /** The editor's deferred-load queue: `null` waits for it, omitted fetches at once. */
  secondaryLoadQueue?: SecondaryLoadQueue | null;
  onPeek: (request: RailPeekRequest) => void;
}

export function EditorRailRelated({ noteId, noteCategories, secondaryLoadQueue, onPeek }: Props) {
  const { loading, related } = useRelatedNotes(noteId, secondaryLoadQueue);
  return <>
    <EditorRailSection sectionId="related" count={loading ? undefined : related.length}>
      {loading ? (
        <p className="editor-rail-empty" role="status">Finding related notes…</p>
      ) : related.length === 0 ? (
        <p className="editor-rail-empty">No related notes yet.</p>
      ) : (
        <ul className="editor-rail-list">
          {related.map((relatedNote) => {
            const title = displayTitle(relatedNote.title, relatedNote.summary);
            const reason = relatedNoteReason(relatedNote, noteCategories);
            return (
              <li key={relatedNote.note_id} className="editor-rail-collectable">
                <button
                  type="button"
                  className="editor-rail-row"
                  aria-label={`Peek ${title}: ${reason}`}
                  onClick={() => onPeek({ noteId: relatedNote.note_id, title })}
                >
                  <span className="editor-rail-row-title">{title}</span>
                  <span className="editor-rail-row-meta">{reason}</span>
                </button>
                <CollectToggle request={{ noteId: relatedNote.note_id, origin: 'related' }} subject={title} />
              </li>
            );
          })}
        </ul>
      )}
    </EditorRailSection>
    {/* Outside the section, so folding it does not hide the list the writer is building. */}
    <CollectedNotesButton />
  </>;
}
