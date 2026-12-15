// What Search's copy controls put on the clipboard: a titled note link in the stored form,
// `[Title](syllepsis://note/<id>)`, and for a passage `#<heading-slug>` of the section it sits in
// (lib/passageLinks.ts decides when a section may be named).

import { copyTextToClipboard } from '../../lib/clipboard';
import { noteLinkMarkdown } from '../../lib/noteLinks';
import { LOCKED_NOTE_LINK_TEXT } from '../../lib/noteLinkText';
import { sectionLinkText, type PassageLinkTarget } from '../../lib/passageLinks';
import { showToast } from '../../lib/toastStore';
import type { SearchHit } from '../../types';
import { searchHitTitle } from './searchHitTitle';

export function searchHitNoteLinkMarkdown(hit: SearchHit): string {
  return noteLinkMarkdown(searchHitTitle(hit), hit.note_id);
}

export function searchHitPassageLinkMarkdown(hit: SearchHit, target: PassageLinkTarget): string {
  if (target.kind === 'section') {
    return noteLinkMarkdown(sectionLinkText(searchHitTitle(hit), target.heading), hit.note_id, target.headingSlug);
  }
  // Locked after the search ran: its title must not reach another note's text (lib/noteLinkText.ts).
  if (target.reason === 'pin-locked') return noteLinkMarkdown(LOCKED_NOTE_LINK_TEXT, hit.note_id);
  return searchHitNoteLinkMarkdown(hit);
}

async function copyLinkMarkdown(markdown: string, copiedMessage: string): Promise<void> {
  const copied = await copyTextToClipboard(markdown);
  showToast(copied
    ? { kind: 'success', message: copiedMessage }
    : { kind: 'error', message: 'Could not copy the link. This device did not allow access to the clipboard.' });
}

function copiedNoteLinkMessage(hit: SearchHit): string {
  return `Copied a link to the note “${searchHitTitle(hit)}”.`;
}

export function copySearchHitNoteLink(hit: SearchHit): Promise<void> {
  return copyLinkMarkdown(searchHitNoteLinkMarkdown(hit), copiedNoteLinkMessage(hit));
}

export function copySearchHitPassageLink(hit: SearchHit, target: PassageLinkTarget): Promise<void> {
  return copyLinkMarkdown(
    searchHitPassageLinkMarkdown(hit, target),
    target.kind === 'section' ? `Copied a link to “${target.heading}”.` : copiedNoteLinkMessage(hit),
  );
}
