import { describe, expect, it } from 'vitest';
import type { PlacementTargetNote } from '../types/placement';
import { LOOSE_NOTES_GROUP_HEADING, filterPlacementTargets, recentTargetOptions } from './placementTargetFiltering';

function target(id: string, title: string, chapterPath: string[], excerpt = ''): PlacementTargetNote {
  return { id, title, chapter_path: chapterPath, excerpt };
}

const TARGETS = [
  target('a', 'Hallway', ['House']),
  target('b', 'Kitchen', ['House']),
  target('c', 'Loose thought', []),
  target('d', 'Raised beds', ['Garden', 'Beds']),
  target('e', 'New Note', ['Garden', 'Beds'], 'Compost ratios'),
];

describe('filterPlacementTargets', () => {
  it('groups consecutive targets by chapter path in book order', () => {
    const { groups } = filterPlacementTargets(TARGETS, '', 40);
    expect(groups.map((group) => [group.heading, group.options.map((option) => option.label)])).toEqual([
      ['House', ['Hallway', 'Kitchen']],
      [LOOSE_NOTES_GROUP_HEADING, ['Loose thought']],
      ['Garden › Beds', ['Raised beds', 'Compost ratios']],
    ]);
  });

  it('matches every typed word against title, first line and chapter path', () => {
    expect(filterPlacementTargets(TARGETS, 'garden compost', 40).groups.flatMap((group) => group.options.map((option) => option.noteId)))
      .toEqual(['e']);
    expect(filterPlacementTargets(TARGETS, 'HOUSE kit', 40).matchedCount).toBe(1);
  });

  it('caps the visible rows and reports how many matched', () => {
    const result = filterPlacementTargets(TARGETS, '', 2);
    expect(result).toMatchObject({ matchedCount: 5, shownCount: 2 });
    expect(result.groups.flatMap((group) => group.options)).toHaveLength(2);
  });
});

describe('recentTargetOptions', () => {
  const targets = [target('n-hall', 'Hallway', ['House']), target('n-beds', 'Raised beds', ['Garden'])];

  it('keeps recent order, drops ids no longer placeable and ones already suggested', () => {
    const options = recentTargetOptions(['n-gone', 'n-beds', 'n-hall'], targets, new Set(['n-hall']));
    expect(options.map((option) => [option.noteId, option.source, option.chapterPathText])).toEqual([['n-beds', 'recent', 'Garden']]);
  });
});
