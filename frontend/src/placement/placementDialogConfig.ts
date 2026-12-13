// Constants and display text for the "Place in book" dialog.

import type { PriorKind } from '../types';
import type { RemovalScope } from '../types/placement';

export const PLACEMENT_DIALOG_CONFIG = {
  /** Wait after the last change of kind / target / join before asking for a preview, so arrowing
   * through the target list does not fire one book-wide preview per row. */
  previewDebounceMilliseconds: 250,
  /** Rows the target list renders after filtering; typing narrows the rest. */
  targetListMaxVisibleRows: 40,
  /** Names listed in "X, Y will now follow this note" before collapsing into "and N more". */
  newlyFollowingMaxNamedNotes: 3,
  /** Notes placed after this session that the picker offers under "Recently used". */
  recentTargetsMaxCount: 5,
} as const;

/** A mouse or trackpad: focusing the filter on open cannot raise a soft keyboard over the dialog. */
export const FINE_POINTER_MEDIA_QUERY = '(pointer: fine)';

/** Join choices in the order the select offers them, with words a writer would use. */
export const PRIOR_KIND_LABELS: Record<PriorKind, string> = {
  new_paragraph: 'New paragraph',
  same_paragraph: 'Same paragraph (runs on)',
  indented_new_paragraph: 'Indented paragraph',
  bullet_point: 'Bullet point',
  numbered_list: 'Numbered list item',
};

export const PRIOR_KIND_ORDER = Object.keys(PRIOR_KIND_LABELS) as PriorKind[];

export const DEFAULT_PLACEMENT_JOIN: PriorKind = 'new_paragraph';

export type PlacementKind = 'after_note' | 'under_category';

export const PLACEMENT_KIND_LABELS: Record<PlacementKind, string> = {
  after_note: 'After note',
  under_category: 'Under heading',
};

export const REMOVAL_SCOPE_LABELS: Record<RemovalScope, string> = {
  only_this_note: 'Only this note',
  this_note_and_following_in_chapter: 'This note and everything after it in its chapter',
};

export const REMOVAL_SCOPE_DESCRIPTIONS: Record<RemovalScope, string> = {
  only_this_note: 'Notes that followed it re-attach to the note before it.',
  this_note_and_following_in_chapter: 'The rest of the chapter, up to the next heading, leaves the book too.',
};

export const REMOVAL_REASSURANCE = 'Nothing is deleted; removed notes return to the Notebox.';

/** Chapter path as one line ("Garden › Beds"); empty for a loose note. */
export function chapterPathLabel(chapterPath: readonly string[]): string {
  return chapterPath.join(' › ');
}
