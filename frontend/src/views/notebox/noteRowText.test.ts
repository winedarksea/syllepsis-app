import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { NoteDto } from '../../types';
import { noteboxNoteFixture } from '../noteboxTestFixtures';
import { noteRowDue, noteRowText } from './noteRowText';

const note = (overrides: Partial<NoteDto>): NoteDto => ({ ...noteboxNoteFixture({ id: 'n', title: 'Title' }), ...overrides });

describe('noteRowText', () => {
  it('falls back to the prose around a fully checked list', () => {
    expect(noteRowText(note({ body: 'Two wedges.\n- [x] order\n- [x] glue' })))
      .toEqual({ secondLine: 'Two wedges.', progress: '2 of 2 done' });
  });

  it('does not repeat a next item the untitled note borrowed as its title', () => {
    expect(noteRowText(note({ title: '', body: '- [ ] Buy cables\nFor the new rig.' })))
      .toEqual({ secondLine: 'For the new rig.', progress: '0 of 1 done' });
    expect(noteRowText(note({ title: '', body: 'Shopping\n- [x] tape\nFor the rig.' })).secondLine).toBe('For the rig.');
  });

  it('masks hidden markup in the next item', () => {
    const { secondLine } = noteRowText(note({ body: '- [ ] Ask ||Dana|| today %%not before noon%%' }));
    expect(secondLine).toBe('Next · Ask … today');
  });
});

describe('noteRowDue', () => {
  beforeEach(() => { vi.useFakeTimers(); vi.setSystemTime(new Date('2026-12-15T12:00:00Z')); });
  afterEach(() => { vi.useRealTimers(); });
  const dueOn = (date: string, kind: 'todo' | 'note' = 'todo') => {
    const dated = noteboxNoteFixture({ id: 'n', title: 'Title', classification: kind });
    dated.metadata.dates.due = { date };
    return dated;
  };
  const BY_UPDATED = { field: 'updated', direction: 'desc' } as const;

  it('gives the year only when it is not this one', () => {
    expect(noteRowDue(dueOn('2026-12-16'), BY_UPDATED)?.text).toBe('Due Dec 16');
    expect(noteRowDue(dueOn('2027-01-04'), BY_UPDATED)?.text).toBe('Due Jan 4, 2027');
  });

  it('is for tasks, and for any open note when the list is sorted by it', () => {
    expect(noteRowDue(dueOn('2026-12-16', 'note'), BY_UPDATED)).toBeNull();
    expect(noteRowDue(dueOn('2026-12-16', 'note'), { field: 'due', direction: 'asc' })?.text).toBe('Due Dec 16');
    const finished = dueOn('2026-12-01');
    finished.metadata.status = 'done';
    // Finished work has nothing due, but its place in a due-date order still needs explaining.
    expect(noteRowDue(finished, BY_UPDATED)).toBeNull();
    expect(noteRowDue(finished, { field: 'due', direction: 'asc' })).toMatchObject({ text: 'Was due Dec 1', toActOn: false });
  });
});
