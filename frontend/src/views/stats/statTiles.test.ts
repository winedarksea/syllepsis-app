import { describe, expect, it } from 'vitest';
import type { BookStats } from '../../types';
import { BOOK_PROGRESS_TILES, STAT_VALUE_UNAVAILABLE, wholePercentOf, type BookProgressSource } from './statTiles';

function progressTile(key: string) {
  const tile = BOOK_PROGRESS_TILES.find((candidate) => candidate.key === key);
  if (!tile) throw new Error(`no progress tile ${key}`);
  return tile;
}

function progressSource(stats: Partial<BookStats>, openTasks: BookProgressSource['openTasks']): BookProgressSource {
  return { stats: { total_notes: 0, sorted_notes: 0, uncategorized_notes: 0, overdue_tasks: 0, ...stats } as BookStats, openTasks };
}

describe('wholePercentOf', () => {
  it('rounds down, so 100% only means every note', () => {
    expect(wholePercentOf(199, 200)).toBe(99);
    expect(wholePercentOf(200, 200)).toBe(100);
    expect(wholePercentOf(1, 3)).toBe(33);
  });

  it('is exact where dividing first would lose a point to floating point', () => {
    // (29 / 100) * 100 === 28.999999999999996 in JS.
    expect(wholePercentOf(29, 100)).toBe(29);
    expect(wholePercentOf(29, 50)).toBe(58);
    for (let total = 1; total <= 300; total += 1) {
      for (let part = 0; part <= total; part += 1) {
        expect(wholePercentOf(part, total)).toBe(Math.floor((part * 100) / total));
      }
    }
  });

  it('has no percent for an empty book', () => {
    expect(wholePercentOf(0, 0)).toBeNull();
  });
});

describe('BOOK_PROGRESS_TILES', () => {
  it('leads with in book, categorized and open tasks, in that order', () => {
    expect(BOOK_PROGRESS_TILES.map((tile) => tile.label)).toEqual(['In book', 'Categorized', 'Open tasks']);
  });

  it('reads in book and categorized shares from book stats', () => {
    const source = progressSource({ total_notes: 8, sorted_notes: 6, uncategorized_notes: 2 }, { status: 'loading' });
    expect(progressTile('in-book').value(source)).toBe('75%');
    expect(progressTile('in-book').progressPercent?.(source)).toBe(75);
    expect(progressTile('in-book').detail?.(source)).toBe('6 of 8 notes placed');
    expect(progressTile('categorized').value(source)).toBe('75%');
    expect(progressTile('categorized').detail?.(source)).toBe('6 of 8 notes have a category');
  });

  it('shows no percent or bar for a book with no notes', () => {
    const source = progressSource({}, { status: 'loaded', count: 0, overdueCount: 0 });
    expect(progressTile('in-book').value(source)).toBe(STAT_VALUE_UNAVAILABLE);
    expect(progressTile('in-book').progressPercent?.(source)).toBeNull();
  });

  it('counts open and overdue tasks from the task list, not from book stats', () => {
    const tile = progressTile('open-tasks');
    expect(tile.value(progressSource({}, { status: 'loaded', count: 5, overdueCount: 2 }))).toBe(5);
    expect(tile.detail?.(progressSource({}, { status: 'loaded', count: 5, overdueCount: 2 }))).toBe('2 overdue');
    // book_stats counts hidden and locked notes as overdue; the Tasks list does not, and wins.
    expect(tile.detail?.(progressSource({ overdue_tasks: 3 }, { status: 'loaded', count: 0, overdueCount: 0 })))
      .toBe('None overdue');
    expect(tile.value(progressSource({}, { status: 'failed' }))).toBe(STAT_VALUE_UNAVAILABLE);
    expect(tile.detail?.(progressSource({}, { status: 'failed' }))).toBe('Could not read the task list');
  });

  it('keeps tile keys unique, so React keys and e2e hooks are stable', () => {
    const keys = BOOK_PROGRESS_TILES.map((tile) => tile.key);
    expect(new Set(keys).size).toBe(keys.length);
  });
});
