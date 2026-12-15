// A search row's link menu: copies a link to the whole note, ready to paste into another note
// (Edit mode turns a pasted note link into a link). Each passage has its own copy control beside
// it (SearchPassageLinkButton), so nothing here has to guess which passage is meant.

import { OverflowMenu, type OverflowMenuEntry } from '../../components/OverflowMenu';
import type { SearchHit } from '../../types';
import { copySearchHitNoteLink } from './searchHitLinks';
import { searchHitTitle } from './searchHitTitle';
import './SearchHitLinkMenu.css';

/** `tabbable`: whether this row holds the list's one Tab stop; the menu follows its row. */
export function SearchHitLinkMenu({ hit, tabbable }: { hit: SearchHit; tabbable: boolean }) {
  const items: OverflowMenuEntry[] = [
    { key: 'copy-note-link', label: 'Copy note link', icon: 'link', onSelect: () => { void copySearchHitNoteLink(hit); } },
  ];
  return (
    <OverflowMenu
      className="sv-hit-link-menu"
      items={items}
      triggerAriaLabel={`Link actions for ${searchHitTitle(hit)}`}
      triggerClassName="btn btn--ghost btn--icon"
      triggerTabIndex={tabbable ? 0 : -1}
      triggerTitle="Link actions"
      menuAriaLabel="Link actions"
    />
  );
}
