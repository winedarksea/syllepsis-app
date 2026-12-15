import { describe, expect, it } from 'vitest';
import { unlockedNote } from '../editor/editorTestFixtures';
import { formatCompactListDate, formatListDate } from './formatDate';
import { listRowDateFor } from './listRowDate';
import type { NoteDto } from '../types';

function noteWithDue(due?: string): NoteDto {
  const base = unlockedNote();
  return {
    ...base,
    metadata: {
      ...base.metadata,
      dates: { created: '2026-11-01T00:00:00Z', updated: '2026-12-03T10:00:00Z', ...(due ? { due: { date: due } } : {}) },
    },
  };
}

describe('listRowDateFor', () => {
  it('shows the date of the sort field with its label', () => {
    expect(listRowDateFor(noteWithDue(), { field: 'created', direction: 'desc' })).toEqual({
      label: 'Created',
      iso: '2026-11-01T00:00:00Z',
      text: `Created ${formatListDate('2026-11-01T00:00:00Z')}`,
      compactText: formatCompactListDate('2026-11-01T00:00:00Z'),
    });
    expect(listRowDateFor(noteWithDue('2026-12-24'), { field: 'due', direction: 'asc' })?.text)
      .toBe(`Due ${formatListDate('2026-12-24')}`);
  });

  it('shows the updated date for a title order', () => {
    expect(listRowDateFor(noteWithDue(), { field: 'title', direction: 'asc' })?.label).toBe('Updated');
  });

  it('is null when the note has no usable date for the field', () => {
    expect(listRowDateFor(noteWithDue(), { field: 'due', direction: 'asc' })).toBeNull();
    expect(listRowDateFor(noteWithDue('not a date'), { field: 'due', direction: 'asc' })).toBeNull();
  });
});
