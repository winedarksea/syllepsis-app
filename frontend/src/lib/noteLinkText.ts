// The visible text of a note link written into a body (`@note`, the ⌘K lookup, Search's Copy
// link): one rule for every route, so the same note gets the same label however it was linked.
//
// A PIN-locked note's title is plaintext on disk, but a link copies it into another note, which is
// indexed, exported and published; locked notes are kept out of all three on purpose. So a link to
// one carries a neutral label, never the title.

import { displayTitle, UNTITLED_DISPLAY_TITLE } from './utils';

/** Link text for a PIN-locked target, whatever its title. */
export const LOCKED_NOTE_LINK_TEXT = 'Locked note';

export interface NoteLabelParts {
  title: string;
  /** The body's first line with text (an untitled note's label). */
  firstLine: string;
  summary: string;
}

/** A note's label: its title, else its first body line, else its summary's first line. */
export function noteTitleOrFirstLineLabel({ title, firstLine, summary }: NoteLabelParts): string {
  const titleOrFirstLine = displayTitle(title, undefined, firstLine);
  if (titleOrFirstLine !== UNTITLED_DISPLAY_TITLE) return titleOrFirstLine;
  return displayTitle(title, summary);
}

/** The text for a link to the note: its label, or the neutral one for a PIN-locked note. */
export function noteLinkText(parts: NoteLabelParts & { pinLocked?: boolean }): string {
  return parts.pinLocked ? LOCKED_NOTE_LINK_TEXT : noteTitleOrFirstLineLabel(parts);
}
