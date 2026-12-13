// The follow-up note "Finish and create follow-up" writes: the frontend twin of core
// `app::tasks::follow_up::follow_up_body` (the dialog previews it, the e2e mock saves it).
// followUpBody.test.ts holds the same expected text as core's follow_up_tests.rs; change both.
import { noteLinkMarkdown } from './noteLinks';

/** Text before the link back to the original (core `FOLLOW_UP_LINK_BACK_PREFIX`). */
export const FOLLOW_UP_LINK_BACK_PREFIX = 'Follow-up to ';
const OPEN_CHECKLIST_ITEM_PREFIX = '- [ ] ';
/** The follow-up's suggested title, before the original's title. */
const FOLLOW_UP_TITLE_PREFIX = 'Follow-up: ';

/** Carried and new items as open checkboxes, a blank line, then the link back. */
export function followUpBody(items: readonly string[], originalLinkLabel: string, originalId: string): string {
  const checklist = items.map((item) => `${OPEN_CHECKLIST_ITEM_PREFIX}${item}\n`).join('');
  return `${checklist}\n${FOLLOW_UP_LINK_BACK_PREFIX}${noteLinkMarkdown(originalLinkLabel, originalId)}\n`;
}

/** The title the dialog suggests for the follow-up. */
export function suggestedFollowUpTitle(originalTitle: string): string {
  return `${FOLLOW_UP_TITLE_PREFIX}${originalTitle.trim()}`;
}

/** Typed new work, one item per non-blank line (the backend refuses multi-line items). */
export function newWorkItems(typedNewWork: string): string[] {
  return typedNewWork.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
}
