import { describe, expect, it } from 'vitest';
import type { NoteDto } from '../types';
import type { DateMetadata } from '../generated/DateMetadata';
import { compareNotesBy, describeSortOrder, withListSortField, type ListSortOrder } from './listSortOrder';

function noteWith(id: string, title: string, dates: Partial<DateMetadata> = {}): NoteDto {
  return {
    id,
    type: 'note',
    title,
    summary: '',
    body: '',
    categories: [],
    sorted: false,
    metadata: {
      classification: {
        kind: 'note',
        basis: 'none',
        checkability: 'none',
        stability: 'evolving',
        priority: 'standard',
        starred: false,
        stylistic_elements: [],
      },
      dates: { created: '2024-01-01T00:00:00Z', updated: '2024-01-02T00:00:00Z', ...dates },
      authorship: {},
      lifecycle: {},
      packs: {},
      kanban: {},
    },
  };
}

function sortedIds(notes: NoteDto[], order: ListSortOrder): string[] {
  return [...notes].sort(compareNotesBy(order)).map((note) => note.id);
}

describe('compareNotesBy', () => {
  const notesByCreated = [
    noteWith('middle', 'b', { created: '2024-02-01T00:00:00Z' }),
    noteWith('oldest', 'c', { created: '2024-01-01T00:00:00Z' }),
    noteWith('newest', 'a', { created: '2024-03-01T00:00:00Z' }),
  ];

  it('orders created dates in both directions', () => {
    expect(sortedIds(notesByCreated, { field: 'created', direction: 'desc' })).toEqual(['newest', 'middle', 'oldest']);
    expect(sortedIds(notesByCreated, { field: 'created', direction: 'asc' })).toEqual(['oldest', 'middle', 'newest']);
  });

  it('orders updated dates latest first', () => {
    const notes = [
      noteWith('older', 'x', { updated: '2024-05-01T00:00:00Z' }),
      noteWith('newer', 'y', { updated: '2024-06-01T00:00:00Z' }),
    ];
    expect(sortedIds(notes, { field: 'updated', direction: 'desc' })).toEqual(['newer', 'older']);
  });

  it('keeps notes without the task date last in either direction', () => {
    const notes = [
      noteWith('undated', 'a'),
      noteWith('late', 'b', { due: { date: '2024-09-01' } }),
      noteWith('relative-only', 'c', { due: { relative_to: 'late', relative_days: 2 } }),
      noteWith('early', 'd', { due: { date: '2024-08-01' } }),
    ];
    const descending = sortedIds(notes, { field: 'due', direction: 'desc' });
    const ascending = sortedIds(notes, { field: 'due', direction: 'asc' });
    expect(descending.slice(0, 2)).toEqual(['late', 'early']);
    expect(ascending.slice(0, 2)).toEqual(['early', 'late']);
    expect(descending.slice(2).sort()).toEqual(['relative-only', 'undated']);
    expect(ascending.slice(2).sort()).toEqual(['relative-only', 'undated']);
  });

  it('orders titles A–Z and Z–A, case-insensitive and numeric-aware, untitled last', () => {
    const notes = [
      noteWith('n10', 'Note 10'),
      noteWith('untitled', '  '),
      noteWith('apple', 'apple'),
      noteWith('n2', 'Note 2'),
      noteWith('banana', 'Banana'),
    ];
    expect(sortedIds(notes, { field: 'title', direction: 'asc' })).toEqual(['apple', 'banana', 'n2', 'n10', 'untitled']);
    expect(sortedIds(notes, { field: 'title', direction: 'desc' })).toEqual(['n10', 'n2', 'banana', 'apple', 'untitled']);
  });

  it('orders by the title the row shows: placeholder titles derive from the body, locked notes do not', () => {
    const derivedFromBody = { ...noteWith('derived', 'New Note'), body: 'Apricot jam' };
    const emptyDerived = { ...noteWith('empty', 'New Note'), body: '   ' };
    const lockedWithBody = { ...noteWith('locked', 'New Note'), body: 'Aardvark', pin_locked: true };
    const notes = [noteWith('banana', 'Banana'), emptyDerived, derivedFromBody, lockedWithBody];
    // The locked note's body never names it, so it is untitled and sorts last with the empty one.
    expect(sortedIds(notes, { field: 'title', direction: 'asc' })).toEqual(['derived', 'banana', 'empty', 'locked']);
    expect(sortedIds(notes, { field: 'title', direction: 'desc' })).toEqual(['banana', 'derived', 'empty', 'locked']);
  });

  it('breaks ties by most recently updated, then id', () => {
    const notes = [
      noteWith('b-same', 'Same', { updated: '2024-01-05T00:00:00Z' }),
      noteWith('a-same', 'Same', { updated: '2024-01-05T00:00:00Z' }),
      noteWith('fresh', 'Same', { updated: '2024-02-01T00:00:00Z' }),
    ];
    expect(sortedIds(notes, { field: 'title', direction: 'asc' })).toEqual(['fresh', 'a-same', 'b-same']);
    expect(sortedIds(notes, { field: 'scheduled', direction: 'asc' })).toEqual(['fresh', 'a-same', 'b-same']);
  });
  it('is antisymmetric and reflexive over missing, unparseable and relative-only dates', () => {
    const notes = [
      noteWith('a', 'Alpha', { due: { date: '2024-08-01' } }),
      noteWith('b', '', { due: { date: 'not a date' } }),
      noteWith('c', 'alpha', { due: { relative_to: 'a', relative_days: 1 } }),
      noteWith('d', 'Beta', { updated: 'garbage' }),
      noteWith('e', 'Beta', { due: { date: '2024-08-01' }, updated: '2024-03-01T00:00:00Z' }),
      noteWith('f', 'Gamma'),
    ];
    const orders: ListSortOrder[] = (['title', 'updated', 'due'] as const).flatMap((field) => (
      (['asc', 'desc'] as const).map((direction) => ({ field, direction }))
    ));
    for (const order of orders) {
      const compare = compareNotesBy(order);
      for (const left of notes) {
        expect(compare(left, left)).toBe(0);
        for (const right of notes) {
          if (left === right) continue;
          const forward = Math.sign(compare(left, right));
          expect(forward).not.toBe(0);
          expect(forward).toBe(-Math.sign(compare(right, left)));
        }
      }
    }
  });
});

describe('describeSortOrder', () => {
  it('gives a compact trigger label and a spoken label', () => {
    expect(describeSortOrder({ field: 'updated', direction: 'desc' })).toEqual({
      shortLabel: 'Updated ↓',
      accessibleLabel: 'Sorted by updated, latest first',
    });
    expect(describeSortOrder({ field: 'due', direction: 'asc' })).toEqual({
      shortLabel: 'Due ↑',
      accessibleLabel: 'Sorted by due, earliest first',
    });
    expect(describeSortOrder({ field: 'title', direction: 'asc' })).toEqual({
      shortLabel: 'Title A–Z',
      accessibleLabel: 'Sorted by title, A to Z',
    });
  });
});

describe('withListSortField', () => {
  it('keeps the direction between date fields and resets it across title and dates', () => {
    expect(withListSortField({ field: 'updated', direction: 'asc' }, 'created')).toEqual({ field: 'created', direction: 'asc' });
    expect(withListSortField({ field: 'updated', direction: 'desc' }, 'title')).toEqual({ field: 'title', direction: 'asc' });
    expect(withListSortField({ field: 'title', direction: 'asc' }, 'due')).toEqual({ field: 'due', direction: 'desc' });
  });

});
