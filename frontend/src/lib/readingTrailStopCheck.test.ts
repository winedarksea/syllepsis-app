import { describe, expect, it, vi } from 'vitest';
import type { NoteDto } from '../types';
import { trailAfterGoingBack, type ReadingTrail, type ReadingTrailNoteEntry } from './readingTrail';
import { trailWithNextStopChecked, type TrailStopLookups } from './readingTrailStopCheck';

const trailNote = (noteId: string): ReadingTrailNoteEntry => ({
  kind: 'note', noteId, mode: 'read', title: noteId, scrollOffsets: { '.editor-read-wrap': 400 },
});

const trailFrom = (...noteIds: string[]): ReadingTrail => ({
  entries: [{ kind: 'view', view: 'unsorted' }, ...noteIds.map(trailNote)],
  scrollToRestore: null,
});

/** A book where `redirects` maps merged-away ids to their target and `trashed` ids sit in the trash. */
function bookLookups(liveNoteIds: string[], redirects: Record<string, string> = {}, trashed: string[] = []): TrailStopLookups {
  const known = new Set([...liveNoteIds, ...trashed]);
  return {
    resolveNoteLink: vi.fn(async (noteId: string) => redirects[noteId] ?? (known.has(noteId) ? noteId : null)),
    getNote: vi.fn(async (noteId: string) => ({
      id: noteId,
      metadata: { lifecycle: trashed.includes(noteId) ? { marked_for_deletion_at: '2026-12-12T00:00:00Z' } : {} },
    }) as unknown as NoteDto),
  };
}

describe('trailWithNextStopChecked', () => {
  it('drops a stop merged into the note now open, so Back goes to the list', async () => {
    const trail = trailFrom('source');
    const checked = await trailWithNextStopChecked(trail, 'target', bookLookups(['target'], { source: 'target' }));
    expect(checked.entries).toEqual([{ kind: 'view', view: 'unsorted' }]);
    expect(trailAfterGoingBack(checked, 'target').destination).toEqual({ kind: 'view', view: 'unsorted' });
  });

  it('points a stop merged into another note at that note, opening it at the top', async () => {
    const checked = await trailWithNextStopChecked(trailFrom('source'), 'reading', bookLookups(['elsewhere', 'reading'], { source: 'elsewhere' }));
    expect(checked.entries.at(-1)).toEqual({ ...trailNote('source'), noteId: 'elsewhere', scrollOffsets: {} });
  });

  it('falls through deleted and trashed stops to the next stop that still exists', async () => {
    const lookups = bookLookups(['kept', 'reading'], {}, ['discarded']);
    const checked = await trailWithNextStopChecked(trailFrom('kept', 'deleted', 'discarded'), 'reading', lookups);
    expect(checked.entries).toEqual([{ kind: 'view', view: 'unsorted' }, trailNote('kept')]);
  });

  it('leaves a trail whose next stop exists untouched, checking only that stop', async () => {
    const trail = trailFrom('first', 'second');
    const lookups = bookLookups(['first', 'second', 'reading']);
    expect(await trailWithNextStopChecked(trail, 'reading', lookups)).toBe(trail);
    expect(lookups.resolveNoteLink).toHaveBeenCalledTimes(1);
  });

  it('keeps a stop it could not look up, so the editor reports the real problem', async () => {
    const trail = trailFrom('unknown');
    const lookups: TrailStopLookups = {
      resolveNoteLink: vi.fn(async () => { throw new Error('book closed'); }),
      getNote: vi.fn(),
    };
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    expect(await trailWithNextStopChecked(trail, 'reading', lookups)).toBe(trail);
  });
});
