// Arrange's model: the book's notes grouped by the heading they sit under, and the placements
// that swap two neighbours. The backend has one reorder primitive, `place_note` (the note keeps
// its own followers; the anchor's followers move behind it), so a swap is expressed as one of two
// placements and each is only used when its read-only preview shows exactly the swapped order.

import { displayTitle } from '../../lib/utils';
import type { PriorKind, RenderItem } from '../../types';
import type { PlacementPreview, PlacementTarget } from '../../types/placement';

export interface ArrangeNote {
  id: string;
  title: string;
  join: PriorKind;
}

export interface ArrangeSection {
  /** Stable key: the heading's category, or a fixed key for notes before the first heading. */
  key: string;
  /** The heading's category name; null for notes before the first heading. */
  category: string | null;
  headingText: string | null;
  depth: number;
  notes: ArrangeNote[];
}

const LEADING_SECTION_KEY = 'arrange-leading-notes';

export function buildArrangeSections(items: readonly RenderItem[]): ArrangeSection[] {
  const sections: ArrangeSection[] = [];
  let current: ArrangeSection | null = null;
  for (const item of items) {
    if (item.kind === 'heading') {
      current = {
        key: `arrange-${item.category || item.text}-${sections.length}`,
        category: item.category || null,
        headingText: item.text,
        depth: item.depth,
        notes: [],
      };
      sections.push(current);
      continue;
    }
    if (!current) {
      current = { key: LEADING_SECTION_KEY, category: null, headingText: null, depth: 0, notes: [] };
      sections.push(current);
    }
    current.notes.push({ id: item.id, title: displayTitle(item.title, item.summary, item.body), join: item.join });
  }
  return sections;
}

/** Every note id in Book View order. */
export function bookNoteOrder(sections: readonly ArrangeSection[]): string[] {
  return sections.flatMap((section) => section.notes.map((note) => note.id));
}

/** One `place_note` call and the neighbours its preview must show for it to be the move asked for. */
export interface ArrangePlacementCandidate {
  noteId: string;
  target: PlacementTarget;
  expectedPreviousId: string | null;
  expectedNextId: string | null;
}

/** Swap `firstId` and the note right after it in the same section. */
export interface AdjacentSwap {
  firstId: string;
  secondId: string;
  /** Placements to try, in order; the first whose preview matches is written. */
  candidates: ArrangePlacementCandidate[];
  /** The whole book order once swapped, to check after the write. */
  expectedOrder: string[];
}

export type ArrangeDirection = 'up' | 'down';

function locateNote(sections: readonly ArrangeSection[], noteId: string) {
  for (const section of sections) {
    const index = section.notes.findIndex((note) => note.id === noteId);
    if (index !== -1) return { section, index };
  }
  return null;
}

function swapInOrder(order: readonly string[], firstId: string, secondId: string): string[] {
  return order.map((id) => (id === firstId ? secondId : id === secondId ? firstId : id));
}

function neighbourIn(order: readonly string[], noteId: string, offset: -1 | 1): string | null {
  const index = order.indexOf(noteId);
  return index === -1 ? null : order[index + offset] ?? null;
}

/** The swap that moves `noteId` one place up or down within its section; null at the section's edge. */
export function planAdjacentMove(
  sections: readonly ArrangeSection[], noteId: string, direction: ArrangeDirection,
): AdjacentSwap | null {
  const located = locateNote(sections, noteId);
  if (!located) return null;
  const { section, index } = located;
  const firstIndex = direction === 'up' ? index - 1 : index;
  if (firstIndex < 0 || firstIndex + 1 >= section.notes.length) return null;
  return planAdjacentSwap(sections, section.notes[firstIndex].id, section.notes[firstIndex + 1].id);
}

/** Two ways to put `second` before `first`:
 *  1. place `first` after `second` (works when `first` has no followers of its own: otherwise
 *     `second` is one of them and the order would loop, which the preview refuses);
 *  2. place `second` where `first` starts: after the note before `first` in its section, or at the
 *     top of the section's category. */
export function planAdjacentSwap(
  sections: readonly ArrangeSection[], firstId: string, secondId: string,
): AdjacentSwap | null {
  const located = locateNote(sections, firstId);
  if (!located) return null;
  const { section, index } = located;
  const first = section.notes[index];
  const second = section.notes[index + 1];
  if (!second || second.id !== secondId) return null;
  const expectedOrder = swapInOrder(bookNoteOrder(sections), firstId, secondId);
  const candidates: ArrangePlacementCandidate[] = [{
    noteId: first.id,
    target: { kind: 'after_note', after_id: second.id, join: first.join },
    expectedPreviousId: second.id,
    expectedNextId: neighbourIn(expectedOrder, first.id, 1),
  }];
  const noteBeforeFirst = section.notes[index - 1];
  const secondPlacedWhereFirstStarts: PlacementTarget | null = noteBeforeFirst
    ? { kind: 'after_note', after_id: noteBeforeFirst.id, join: second.join }
    : section.category ? { kind: 'under_category', category: section.category } : null;
  if (secondPlacedWhereFirstStarts) {
    candidates.push({
      noteId: second.id,
      target: secondPlacedWhereFirstStarts,
      expectedPreviousId: neighbourIn(expectedOrder, second.id, -1),
      expectedNextId: first.id,
    });
  }
  return { firstId, secondId, candidates, expectedOrder };
}

/** What a Move… placement changed, so Undo can put the note back between its old neighbours. */
export interface RecordedNotePosition {
  noteId: string;
  title: string;
  /** The order before the move. */
  orderBefore: string[];
  candidates: ArrangePlacementCandidate[];
}

/** Undo for a Move…: place the note after its old predecessor in its old section (or at the top
 *  of that section's category), accepted only if the preview shows the old neighbours again. */
export function recordNotePosition(sections: readonly ArrangeSection[], noteId: string): RecordedNotePosition | null {
  const located = locateNote(sections, noteId);
  if (!located) return null;
  const { section, index } = located;
  const note = section.notes[index];
  const orderBefore = bookNoteOrder(sections);
  const previousInSection = section.notes[index - 1];
  const target: PlacementTarget | null = previousInSection
    ? { kind: 'after_note', after_id: previousInSection.id, join: note.join }
    : section.category ? { kind: 'under_category', category: section.category } : null;
  return {
    noteId,
    title: note.title,
    orderBefore,
    candidates: target ? [{
      noteId,
      target,
      expectedPreviousId: neighbourIn(orderBefore, noteId, -1),
      expectedNextId: neighbourIn(orderBefore, noteId, 1),
    }] : [],
  };
}

/** Whether a preview shows exactly the neighbours the candidate is meant to produce, and re-points
 *  no follower beyond the note meant to come right after it. Matching neighbours alone is not
 *  enough: a second follower of the anchor (a branch further down) would be re-pointed unseen,
 *  and Undo could not give it back its old place. */
export function previewMatchesCandidate(preview: PlacementPreview, candidate: ArrangePlacementCandidate): boolean {
  if (preview.refusal_reason || !preview.shown_in_book_view) return false;
  const repointsOnlyTheExpectedNext = preview.newly_following
    .every((follower) => follower.id === candidate.expectedNextId);
  return repointsOnlyTheExpectedNext
    && (preview.previous?.id ?? null) === candidate.expectedPreviousId
    && (preview.next?.id ?? null) === candidate.expectedNextId;
}

export function ordersEqual(first: readonly string[], second: readonly string[]): boolean {
  return first.length === second.length && first.every((id, index) => id === second[index]);
}

/** Notes waiting for a place (`noteAwaitsPlacement`) per category, for the per-chapter link. */
export function countUnplacedNotesByCategory(
  unplacedNotes: readonly { categories: readonly string[] }[],
): ReadonlyMap<string, number> {
  const counts = new Map<string, number>();
  for (const note of unplacedNotes) {
    for (const category of new Set(note.categories)) counts.set(category, (counts.get(category) ?? 0) + 1);
  }
  return counts;
}

export function unplacedNotesLinkLabel(count: number, category: string): string {
  return `${count} unplaced ${count === 1 ? 'note' : 'notes'} tagged #${category}`;
}
