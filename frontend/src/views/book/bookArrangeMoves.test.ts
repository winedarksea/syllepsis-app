// Arrange's moves against the mocked backend, whose placement follows core's plan (the note keeps
// its followers; the anchor's followers re-point to it), so each case shows which of the two
// placements a swap needs and that a swap with no exact single placement writes nothing.

import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { RenderItem } from '../../types';
import { bookNoteOrder, buildArrangeSections, planAdjacentMove } from './bookArrangeModel';
import { ARRANGE_MESSAGES, findVerifiedPlacement, undoAdjacentSwap, writeArrangePlacement } from './bookArrangeMoves';
import {
  arrangeTestBackend, arrangeTestPlacementApi, noteIdTitled as idOf, openArrangeTestBook,
} from './bookArrangeTestBackend';

vi.mock('../../lib/api', () => ({ api: { bookView: () => arrangeTestBackend.call('book_view') } }));
vi.mock('../../lib/placementApi', async () => ({
  placementApi: (await import('./bookArrangeTestBackend')).arrangeTestPlacementApi,
}));

type MockNote = { id: string; title: string };
const callMock = (command: string, args?: Record<string, unknown>) => arrangeTestBackend.call(command, args);
const liveNotes = () => arrangeTestBackend.liveNotes();

beforeEach(async () => {
  vi.restoreAllMocks();
  await openArrangeTestBook();
});

const placeAfter = (noteId: string, anchorId: string) => callMock('place_note', {
  id: noteId, target: { kind: 'after_note', after_id: anchorId, join: 'new_paragraph' }, addCategory: null,
});

const sectionsNow = async () => buildArrangeSections(await callMock('book_view') as RenderItem[]);
const principlesOrder = async () => {
  const sections = await sectionsNow();
  const titleById = new Map(liveNotes().map((note) => [note.id, note.title]));
  return sections.find((section) => section.category === 'principles')!.notes.map((note) => titleById.get(note.id));
};

async function moveAndExpectWritten(title: string, direction: 'up' | 'down') {
  const swap = planAdjacentMove(await sectionsNow(), idOf(title), direction)!;
  const verified = await findVerifiedPlacement(swap.candidates, ARRANGE_MESSAGES.noSingleStepMove);
  expect(verified.kind).toBe('ready');
  if (verified.kind === 'ready') await writeArrangePlacement(verified.candidate);
  expect(bookNoteOrder(await sectionsNow())).toEqual(swap.expectedOrder);
  return swap;
}

describe('Arrange moves', () => {
  it('swaps two chapter openers by placing the upper one after the lower one, and undoes it', async () => {
    expect(await principlesOrder()).toEqual(['Function over form', 'Get it right the first time', 'Private spaces can be small']);
    const swap = await moveAndExpectWritten('Private spaces can be small', 'up');
    expect(await principlesOrder()).toEqual(['Function over form', 'Private spaces can be small', 'Get it right the first time']);
    expect(await undoAdjacentSwap(swap)).toEqual({ kind: 'undone' });
    expect(await principlesOrder()).toEqual(['Function over form', 'Get it right the first time', 'Private spaces can be small']);
  });

  it('swaps a note with the note it follows by placing it where that note starts, and undoes it', async () => {
    const anchor = idOf('Function over form');
    const [first, second] = await callMock('unsorted_notes') as MockNote[];
    await callMock('place_note', { id: first.id, target: { kind: 'after_note', after_id: anchor, join: 'new_paragraph' }, addCategory: null });
    await callMock('place_note', { id: second.id, target: { kind: 'after_note', after_id: first.id, join: 'new_paragraph' }, addCategory: null });
    const before = bookNoteOrder(await sectionsNow());
    const swap = await moveAndExpectWritten(second.title, 'up');
    expect(await undoAdjacentSwap(swap)).toEqual({ kind: 'undone' });
    expect(bookNoteOrder(await sectionsNow())).toEqual(before);
  });

  it('writes nothing when no single placement gives the swapped order', async () => {
    // Function over form → Get it right: the follower cannot open the chapter in one placement
    // (openers are ordered by age), and its predecessor cannot follow it (a loop).
    await callMock('place_note', {
      id: idOf('Get it right the first time'),
      target: { kind: 'after_note', after_id: idOf('Function over form'), join: 'new_paragraph' },
      addCategory: null,
    });
    const before = bookNoteOrder(await sectionsNow());
    const swap = planAdjacentMove(await sectionsNow(), idOf('Get it right the first time'), 'up')!;
    const verified = await findVerifiedPlacement(swap.candidates, ARRANGE_MESSAGES.noSingleStepMove);
    expect(verified).toEqual({ kind: 'refused', reason: ARRANGE_MESSAGES.noSingleStepMove });
    expect(bookNoteOrder(await sectionsNow())).toEqual(before);
  });

  it('refuses an undo once the pair no longer stands together', async () => {
    const swap = await moveAndExpectWritten('Private spaces can be small', 'up');
    await moveAndExpectWritten('Private spaces can be small', 'up');
    expect(await undoAdjacentSwap(swap)).toEqual({ kind: 'refused', reason: ARRANGE_MESSAGES.orderChangedSinceMove });
  });

  it('refuses a move that would also re-point a second follower of the anchor', async () => {
    // Get it right gains two direct followers (a branch, as a synced edit can leave). Placing
    // Function over form after it would put both behind Function over form: same neighbours, but
    // the second branch's link changes unseen and Undo could not restore it.
    const anchor = idOf('Get it right the first time');
    const [branchOne, branchTwo] = await callMock('unsorted_notes') as MockNote[];
    await placeAfter(branchOne.id, anchor);
    await placeAfter(branchTwo.id, branchOne.id);
    // place_note always chains, so the branch is made by pointing the second note at the anchor.
    const branchTwoStored = liveNotes().find((note) => note.id === branchTwo.id) as MockNote & { prior: { target: { note: string } } };
    branchTwoStored.prior = { ...branchTwoStored.prior, target: { note: anchor } };
    const before = bookNoteOrder(await sectionsNow());
    const swap = planAdjacentMove(await sectionsNow(), anchor, 'up')!;
    const verified = await findVerifiedPlacement(swap.candidates, ARRANGE_MESSAGES.noSingleStepMove);
    expect(verified).toEqual({ kind: 'refused', reason: ARRANGE_MESSAGES.noSingleStepMove });
    expect(bookNoteOrder(await sectionsNow())).toEqual(before);
  });

  it('says the backend\'s own reason when it refuses every way to make the move', async () => {
    vi.spyOn(arrangeTestPlacementApi, 'previewNotePlacement').mockResolvedValue({
      previous: null, next: null, chapter_path: [], newly_following: [], shown_in_book_view: false,
      refusal_reason: 'That note is locked.',
    });
    const swap = planAdjacentMove(await sectionsNow(), idOf('Private spaces can be small'), 'up')!;
    expect(swap.candidates.length).toBeGreaterThan(1);
    expect(await findVerifiedPlacement(swap.candidates, ARRANGE_MESSAGES.noSingleStepMove))
      .toEqual({ kind: 'refused', reason: 'That note is locked.' });
  });
});
