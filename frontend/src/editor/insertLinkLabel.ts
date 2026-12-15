// What the lookup's and the peek's insert button says: where the link will go, so a passage link
// never turns into a note link unnoticed.

import type { PassageLinkTarget } from '../lib/passageLinks';
import { truncateWithEllipsis } from '../lib/utils';

export const INSERT_NOTE_LINK_LABEL = 'Insert note link';
/** Longer headings are cut so the buttons still fit a phone's dialog. */
const HEADING_IN_BUTTON_MAX_CHARS = 28;

/** `target` null: the note itself was chosen. */
export function insertLinkLabel(target: PassageLinkTarget | null): string {
  return target?.kind === 'section'
    ? `Insert link to ${truncateWithEllipsis(target.heading, HEADING_IN_BUTTON_MAX_CHARS)}`
    : INSERT_NOTE_LINK_LABEL;
}
