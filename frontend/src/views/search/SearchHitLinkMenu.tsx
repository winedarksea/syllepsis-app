// A search row's link actions: copy a link to the note, or to the section of its best passage,
// ready to paste into another note (Edit mode turns a pasted note link into a link).

import { OverflowMenu, type OverflowMenuEntry } from '../../components/OverflowMenu';
import { copyTextToClipboard } from '../../lib/clipboard';
import { showToast } from '../../lib/toastStore';
import type { SearchHit } from '../../types';
import { searchHitTitle } from './searchHitTitle';
import { linkablePassageOf, searchHitNoteLinkMarkdown, searchHitPassageLinkMarkdown } from './searchHitLinks';
import './SearchHitLinkMenu.css';

async function copyLink(markdown: string, copiedMessage: string) {
  const copied = await copyTextToClipboard(markdown);
  showToast(copied
    ? { kind: 'success', message: copiedMessage }
    : { kind: 'error', message: 'Could not copy the link. This device did not allow access to the clipboard.' });
}

/** `tabbable`: whether this row holds the list's one Tab stop; the menu follows its row. */
export function SearchHitLinkMenu({ hit, tabbable }: { hit: SearchHit; tabbable: boolean }) {
  const title = searchHitTitle(hit);
  const passage = linkablePassageOf(hit);
  const items: OverflowMenuEntry[] = [
    {
      key: 'copy-link',
      label: 'Copy link',
      icon: 'link',
      onSelect: () => { void copyLink(searchHitNoteLinkMarkdown(hit), `Copied a link to “${title}”.`); },
    },
    {
      key: 'copy-passage-link',
      label: 'Copy passage link',
      icon: 'segment',
      disabled: passage === null,
      title: passage ? `Links to the section “${passage.heading}”` : 'The match is not under a heading',
      onSelect: () => {
        if (passage) void copyLink(searchHitPassageLinkMarkdown(hit, passage), `Copied a link to “${passage.heading}”.`);
      },
    },
  ];
  return (
    <OverflowMenu
      className="sv-hit-link-menu"
      items={items}
      triggerAriaLabel={`Link actions for ${title}`}
      triggerClassName="btn btn--ghost btn--icon"
      triggerTabIndex={tabbable ? 0 : -1}
      triggerTitle="Link actions"
      menuAriaLabel="Link actions"
    />
  );
}
