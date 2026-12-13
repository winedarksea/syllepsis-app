// Notebox ▸ This import lists the batch's notes still to review in groups: possible repeats first
// (usually trashed or merged, so dealt with before anything is placed), then each category, then
// Uncategorized. The list order is the group order, so the editor's Previous/Next walk the same
// sequence the writer sees.

import type { NoteDto } from '../../types';

export interface ImportReviewGroup {
  key: string;
  label: string;
}

const POSSIBLE_REPEATS_GROUP: ImportReviewGroup = { key: 'possible-repeats', label: 'Possible repeats' };
const UNCATEGORIZED_GROUP: ImportReviewGroup = { key: 'uncategorized', label: 'Uncategorized' };
const CATEGORY_GROUP_KEY_PREFIX = 'category:';

/** Where groups sort: repeats, then categories by name, then Uncategorized. */
const GROUP_RANK = { possibleRepeats: 0, category: 1, uncategorized: 2 } as const;

function groupRankOf(group: ImportReviewGroup): number {
  if (group.key === POSSIBLE_REPEATS_GROUP.key) return GROUP_RANK.possibleRepeats;
  if (group.key === UNCATEGORIZED_GROUP.key) return GROUP_RANK.uncategorized;
  return GROUP_RANK.category;
}

/** A note's group. A note in several categories goes under the first, so it appears once. */
export function importReviewGroupOf(
  note: NoteDto,
  possibleRepeatNoteIds: ReadonlySet<string>,
  categoryLabel: (categoryName: string) => string,
): ImportReviewGroup {
  if (possibleRepeatNoteIds.has(note.id)) return POSSIBLE_REPEATS_GROUP;
  const firstCategory = note.categories[0];
  if (!firstCategory) return UNCATEGORIZED_GROUP;
  return { key: `${CATEGORY_GROUP_KEY_PREFIX}${firstCategory}`, label: categoryLabel(firstCategory) };
}

/** `notes` (already in the chosen sort order) regrouped; the sort order holds within a group. */
export function orderNotesByImportReviewGroup(
  notes: readonly NoteDto[],
  possibleRepeatNoteIds: ReadonlySet<string>,
  categoryLabel: (categoryName: string) => string,
): NoteDto[] {
  const groupOf = (note: NoteDto) => importReviewGroupOf(note, possibleRepeatNoteIds, categoryLabel);
  return notes
    .map((note, position) => ({ note, position, group: groupOf(note) }))
    .sort((left, right) => (
      groupRankOf(left.group) - groupRankOf(right.group)
      || left.group.label.localeCompare(right.group.label)
      || left.group.key.localeCompare(right.group.key)
      || left.position - right.position
    ))
    .map(({ note }) => note);
}

export interface ImportReviewGroupHeading extends ImportReviewGroup {
  /** Notes in the whole group, not just the rendered window. */
  noteCount: number;
}

/** The heading to show above each group's first note, keyed by that note's id. */
export function importReviewGroupHeadings(
  orderedNotes: readonly NoteDto[],
  possibleRepeatNoteIds: ReadonlySet<string>,
  categoryLabel: (categoryName: string) => string,
): Map<string, ImportReviewGroupHeading> {
  const headings = new Map<string, ImportReviewGroupHeading>();
  let currentHeading: ImportReviewGroupHeading | null = null;
  for (const note of orderedNotes) {
    const group = importReviewGroupOf(note, possibleRepeatNoteIds, categoryLabel);
    if (currentHeading?.key === group.key) {
      currentHeading.noteCount += 1;
      continue;
    }
    currentHeading = { ...group, noteCount: 1 };
    headings.set(note.id, currentHeading);
  }
  return headings;
}
