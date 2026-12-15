// A search row's menu: copies a link to the whole note, ready to paste into another note (Edit mode
// turns a pasted note link into a link), and collects the note. Each passage has its own copy and
// collect controls beside it, so nothing here has to guess which passage is meant.

import { OverflowMenu, type OverflowMenuEntry } from '../../components/OverflowMenu';
import { useIsCollected } from '../../collected/collectedNotesStore';
import { toggleCollected } from '../../collected/collectNote';
import type { SearchHit } from '../../types';
import { copySearchHitNoteLink } from './searchHitLinks';
import { searchHitTitle } from './searchHitTitle';
import './SearchHitLinkMenu.css';

interface SearchHitLinkMenuProps {
  hit: SearchHit;
  query: string;
  /** Whether this row holds the list's one Tab stop; the menu follows its row. */
  tabbable: boolean;
}

export function SearchHitLinkMenu({ hit, query, tabbable }: SearchHitLinkMenuProps) {
  const collected = useIsCollected(hit.note_id);
  const items: OverflowMenuEntry[] = [
    { key: 'copy-note-link', label: 'Copy note link', icon: 'link', onSelect: () => { void copySearchHitNoteLink(hit); } },
    // A trashed note cannot be linked from a draft.
    ...(hit.marked_for_deletion_at ? [] : [{
      key: 'collect-note',
      label: collected ? 'Remove from collected' : 'Collect note',
      icon: collected ? 'library_add_check' : 'library_add',
      onSelect: () => toggleCollected({ noteId: hit.note_id, origin: 'search', searchQuery: query }),
    }]),
  ];
  return (
    <OverflowMenu
      className="sv-hit-link-menu"
      items={items}
      triggerAriaLabel={`Actions for ${searchHitTitle(hit)}`}
      triggerClassName="btn btn--ghost btn--icon"
      triggerTabIndex={tabbable ? 0 : -1}
      triggerTitle="Note actions"
      menuAriaLabel="Note actions"
    />
  );
}
