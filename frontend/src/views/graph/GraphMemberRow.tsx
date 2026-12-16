// One note in the Graph's panel: its title, an excerpt (so the writer can judge it without opening
// it), why it belongs, and what it is. The selected note also gets Open, Peek and Collect.

import { useEffect, useId, useRef, useState, type RefObject } from 'react';
import { CollectedExcerpt } from '../../collected/CollectedExcerpt';
import { CollectToggle } from '../../collected/CollectToggle';
import { collectedEntryKey, useIsCollected, type CollectedEntry } from '../../collected/collectedNotesStore';
import { loadCollectedNote, type CollectedNoteLoad } from '../../collected/loadCollectedNotes';
import { Icon } from '../../components/Icon';
import { useStore } from '../../lib/store';
import { humanize } from '../../lib/utils';
import type { GraphAnalysisNode } from '../../types';
import { NOTEBOX_CLASSIFICATIONS } from '../noteboxOptions';
import { graphNodeTitle } from './graphSelection';
import { useHasBeenOnScreen } from './useHasBeenOnScreen';

const COLLECTED_MARK_SIZE_PX = 14;

interface GraphMemberRowProps {
  node: GraphAnalysisNode;
  selected: boolean;
  reasons: readonly string[];
  buttonRef?: RefObject<HTMLButtonElement | null>;
  onSelect: () => void;
  onOpen: () => void;
  onPeek: () => void;
}

/** What the note is: a table, a picture, or the kind of text the writer called it. */
function graphNodeRole(node: GraphAnalysisNode): string {
  return node.type === 'note' ? NOTEBOX_CLASSIFICATIONS[node.classification] : humanize(node.type);
}

/** The note as it is now, under the rules for collected notes: the Graph also lists notes kept out
 * of search, and those get no excerpt and no Collect. Null while loading or with no `noteId`. */
function useMemberNoteLoad(noteId: string | null): CollectedNoteLoad | null {
  const [loaded, setLoaded] = useState<{ noteId: string; load: CollectedNoteLoad } | null>(null);
  useEffect(() => {
    if (noteId === null) return;
    let cancelled = false;
    const entry: CollectedEntry = { key: collectedEntryKey(noteId), noteId, origin: 'graph', passage: null, searchQuery: '' };
    void loadCollectedNote(entry, useStore.getState().categories).then((load) => {
      if (!cancelled) setLoaded({ noteId, load });
    });
    return () => { cancelled = true; };
  }, [noteId]);
  return loaded?.noteId === noteId ? loaded.load : null;
}

export function GraphMemberRow({ node, selected, reasons, buttonRef, onSelect, onOpen, onPeek }: GraphMemberRowProps) {
  const id = useId();
  const rowRef = useRef<HTMLLIElement>(null);
  // Each excerpt is read from the note, so a large cluster reads only the rows looked at.
  const hasBeenOnScreen = useHasBeenOnScreen(rowRef);
  const load = useMemberNoteLoad(selected || hasBeenOnScreen ? node.id : null);
  const collected = useIsCollected(node.id);
  const excerptSource = load?.status === 'available' ? load.loaded : null;
  const title = graphNodeTitle(node);

  // The excerpt makes the row taller after the panel scrolled to it: bring its actions back in.
  useEffect(() => {
    if (selected && excerptSource) rowRef.current?.scrollIntoView?.({ block: 'nearest' });
  }, [selected, excerptSource]);

  return (
    <li ref={rowRef} className={`list-row gv-member-row${selected ? ' is-selected' : ''}`}>
      <button
        ref={buttonRef}
        type="button"
        className="list-row__body"
        aria-pressed={selected}
        // Named by title and reasons; the excerpt, up to a paragraph long, is its description.
        aria-labelledby={`${id}-title ${id}-reasons`}
        aria-describedby={excerptSource ? `${id}-excerpt` : undefined}
        onClick={onSelect}
      >
        <span className="list-row__title" id={`${id}-title`}>{title}</span>
        {excerptSource && <span id={`${id}-excerpt`}><CollectedExcerpt loaded={excerptSource} /></span>}
        <span className="list-row__preview gv-member-reasons" id={`${id}-reasons`}>{reasons.join(' · ')}</span>
        <span className="list-row__meta-line">
          <span>{graphNodeRole(node)}</span>
          {collected && !selected && (
            <span className="gv-member-collected"><Icon name="check" size={COLLECTED_MARK_SIZE_PX} />Collected</span>
          )}
        </span>
      </button>
      {selected && (
        <div className="list-row__action-strip gv-panel-actions">
          <button type="button" className="btn btn--sm btn--primary" aria-label={`Open “${title}”`} onClick={onOpen}>Open</button>
          <button type="button" className="btn btn--sm btn--ghost" aria-label={`Peek at “${title}”`} onClick={onPeek}>Peek</button>
          {load?.status !== 'withheld' && <CollectToggle request={{ noteId: node.id, origin: 'graph' }} subject={title} labelled />}
        </div>
      )}
    </li>
  );
}
