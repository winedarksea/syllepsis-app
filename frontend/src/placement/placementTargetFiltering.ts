// Pure list-building for the "After note" target picker: suggestions first, then the book's
// placeable notes filtered by the typed text and grouped by chapter, capped to a visible window.

import { displayTitle } from '../lib/utils';
import type { PlacementAnchor, PlacementTargetNote } from '../types/placement';
import { chapterPathLabel } from './placementDialogConfig';

export type PlacementTargetOptionSource = 'suggestion' | 'recent' | 'book';

export interface PlacementTargetOption {
  /** Unique within the picker: a note can be listed both as a suggestion and in its chapter. */
  optionKey: string;
  noteId: string;
  label: string;
  chapterPathText: string;
  source: PlacementTargetOptionSource;
}

export interface PlacementTargetGroup {
  groupKey: string;
  heading: string;
  options: PlacementTargetOption[];
}

export interface FilteredPlacementTargets {
  groups: PlacementTargetGroup[];
  /** Matches before the visible-row cap. */
  matchedCount: number;
  shownCount: number;
}

export const LOOSE_NOTES_GROUP_HEADING = 'Not under a heading';
export const SUGGESTIONS_GROUP_HEADING = 'Suggested';
export const RECENT_TARGETS_GROUP_HEADING = 'Recently used';

export function suggestionTargetOptions(anchors: readonly PlacementAnchor[]): PlacementTargetOption[] {
  return anchors.map((anchor) => ({
    optionKey: `suggestion:${anchor.note_id}`,
    noteId: anchor.note_id,
    label: displayTitle(anchor.title, anchor.summary, anchor.body_first_line),
    chapterPathText: chapterPathLabel(anchor.chapter_path),
    source: 'suggestion',
  }));
}

function bookTargetOption(target: PlacementTargetNote, source: PlacementTargetOptionSource = 'book'): PlacementTargetOption {
  return {
    optionKey: `${source}:${target.id}`,
    noteId: target.id,
    label: displayTitle(target.title, '', target.excerpt),
    chapterPathText: chapterPathLabel(target.chapter_path),
    source,
  };
}

/** Recently used targets that are still placeable in this book, newest first, minus the ones the
 * suggestions already list. */
export function recentTargetOptions(
  recentNoteIds: readonly string[],
  targets: readonly PlacementTargetNote[],
  alreadyListedNoteIds: ReadonlySet<string>,
): PlacementTargetOption[] {
  const targetsById = new Map(targets.map((target) => [target.id, target]));
  return recentNoteIds.flatMap((noteId) => {
    const target = targetsById.get(noteId);
    return target && !alreadyListedNoteIds.has(noteId) ? [bookTargetOption(target, 'recent')] : [];
  });
}

function queryTerms(query: string): string[] {
  return query.toLowerCase().split(/\s+/).filter(Boolean);
}

/** Every typed word must appear in the title, first line or chapter path (any order). */
function targetMatchesTerms(target: PlacementTargetNote, terms: readonly string[]): boolean {
  if (terms.length === 0) return true;
  const haystack = `${target.title}\n${target.excerpt}\n${target.chapter_path.join('\n')}`.toLowerCase();
  return terms.every((term) => haystack.includes(term));
}

/** Matching targets in Book View order, grouped where consecutive targets share a chapter path,
 * at most `maxVisibleRows` rows. */
export function filterPlacementTargets(
  targets: readonly PlacementTargetNote[],
  query: string,
  maxVisibleRows: number,
): FilteredPlacementTargets {
  const terms = queryTerms(query);
  const matching = targets.filter((target) => targetMatchesTerms(target, terms));
  const visible = matching.slice(0, maxVisibleRows);
  const groups: PlacementTargetGroup[] = [];
  for (const target of visible) {
    const option = bookTargetOption(target);
    const lastGroup = groups[groups.length - 1];
    const heading = option.chapterPathText || LOOSE_NOTES_GROUP_HEADING;
    if (lastGroup && lastGroup.heading === heading) lastGroup.options.push(option);
    else groups.push({ groupKey: `group:${groups.length}:${heading}`, heading, options: [option] });
  }
  return { groups, matchedCount: matching.length, shownCount: visible.length };
}
