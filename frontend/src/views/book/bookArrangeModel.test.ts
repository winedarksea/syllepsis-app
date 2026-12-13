import { describe, expect, it } from 'vitest';
import type { RenderItem } from '../../types';
import type { PlacementPreview } from '../../types/placement';
import {
  bookNoteOrder, buildArrangeSections, countUnplacedNotesByCategory, planAdjacentMove, previewMatchesCandidate,
  recordNotePosition, unplacedNotesLinkLabel,
} from './bookArrangeModel';

const heading = (category: string, text: string, depth = 0): RenderItem => ({
  kind: 'heading', level: depth + 1, depth, text, category,
});
const note = (id: string, title = id): RenderItem => ({
  kind: 'note', id, title, summary: '', body: '', join: 'new_paragraph',
  list_depth: 0, indented: false, numbered: false, pin_locked: false,
});

const ITEMS: RenderItem[] = [
  note('loose'),
  heading('principles', 'Design Principles'), note('a'), note('b'), note('c'),
  heading('envelope', 'Building Envelope'), heading('insulation', 'Insulation', 1), note('d'),
];

const readyPreview = (previousId: string | null, nextId: string | null): PlacementPreview => ({
  previous: previousId ? { id: previousId, title: previousId } : null,
  next: nextId ? { id: nextId, title: nextId } : null,
  chapter_path: [], newly_following: [], shown_in_book_view: true, refusal_reason: null,
});

describe('buildArrangeSections', () => {
  it('groups notes under the heading before them, keeping empty chapters and leading notes', () => {
    const sections = buildArrangeSections(ITEMS);
    expect(sections.map((section) => [section.category, section.notes.map((entry) => entry.id)])).toEqual([
      [null, ['loose']], ['principles', ['a', 'b', 'c']], ['envelope', []], ['insulation', ['d']],
    ]);
    expect(sections[3].depth).toBe(1);
    expect(bookNoteOrder(sections)).toEqual(['loose', 'a', 'b', 'c', 'd']);
  });

  it('labels an untitled note by its body, as Book View does', () => {
    const [section] = buildArrangeSections([{ ...note('x', ''), body: 'First line of the body' } as RenderItem]);
    expect(section.notes[0].title).toBe('First line of the body');
  });
});

describe('planAdjacentMove', () => {
  const sections = buildArrangeSections(ITEMS);

  it('moves up by swapping with the note above: place it after me, or me where it starts', () => {
    const swap = planAdjacentMove(sections, 'c', 'up')!;
    expect(swap.expectedOrder).toEqual(['loose', 'a', 'c', 'b', 'd']);
    expect(swap.candidates).toEqual([
      { noteId: 'b', target: { kind: 'after_note', after_id: 'c', join: 'new_paragraph' }, expectedPreviousId: 'c', expectedNextId: 'd' },
      { noteId: 'c', target: { kind: 'after_note', after_id: 'a', join: 'new_paragraph' }, expectedPreviousId: 'a', expectedNextId: 'b' },
    ]);
  });

  it('moves the chapter\'s first note down by opening the chapter with the second one', () => {
    const swap = planAdjacentMove(sections, 'a', 'down')!;
    expect(swap.candidates[1]).toEqual({
      noteId: 'b', target: { kind: 'under_category', category: 'principles' }, expectedPreviousId: 'loose', expectedNextId: 'a',
    });
  });

  it('stops at the chapter edges and offers no second way before the first heading', () => {
    expect(planAdjacentMove(sections, 'a', 'up')).toBeNull();
    expect(planAdjacentMove(sections, 'c', 'down')).toBeNull();
    expect(planAdjacentMove(sections, 'd', 'up')).toBeNull();
    expect(planAdjacentMove(sections, 'missing', 'up')).toBeNull();
  });
});

describe('previewMatchesCandidate', () => {
  const [candidate] = planAdjacentMove(buildArrangeSections(ITEMS), 'c', 'up')!.candidates;

  it('accepts only the exact neighbours the swap needs', () => {
    expect(previewMatchesCandidate(readyPreview('c', 'd'), candidate)).toBe(true);
    expect(previewMatchesCandidate(readyPreview('c', null), candidate)).toBe(false);
    expect(previewMatchesCandidate(readyPreview('a', 'd'), candidate)).toBe(false);
  });

  it('accepts re-pointing the note meant to follow, but no other follower', () => {
    const following = (...ids: string[]) => ({ ...readyPreview('c', 'd'), newly_following: ids.map((id) => ({ id, title: id })) });
    expect(previewMatchesCandidate(following('d'), candidate)).toBe(true);
    expect(previewMatchesCandidate(following('d', 'sibling-branch'), candidate)).toBe(false);
    expect(previewMatchesCandidate(following('sibling-branch'), candidate)).toBe(false);
  });

  it('rejects a refused or hidden placement', () => {
    expect(previewMatchesCandidate({ ...readyPreview('c', 'd'), refusal_reason: 'loop' }, candidate)).toBe(false);
    expect(previewMatchesCandidate({ ...readyPreview('c', 'd'), shown_in_book_view: false }, candidate)).toBe(false);
  });
});

describe('recordNotePosition', () => {
  const sections = buildArrangeSections(ITEMS);

  it('puts a note back after its old predecessor, expecting its old neighbours', () => {
    expect(recordNotePosition(sections, 'b')!.candidates).toEqual([{
      noteId: 'b', target: { kind: 'after_note', after_id: 'a', join: 'new_paragraph' }, expectedPreviousId: 'a', expectedNextId: 'c',
    }]);
  });

  it('puts a chapter opener back at the top of its chapter; a loose note has no way back', () => {
    expect(recordNotePosition(sections, 'a')!.candidates[0].target).toEqual({ kind: 'under_category', category: 'principles' });
    expect(recordNotePosition(sections, 'loose')!.candidates).toEqual([]);
  });
});

describe('unplaced notes per chapter', () => {
  it('counts each note once per category it carries', () => {
    const counts = countUnplacedNotesByCategory([
      { categories: ['windows', 'budget'] }, { categories: ['windows', 'windows'] }, { categories: [] },
    ]);
    expect([...counts.entries()]).toEqual([['windows', 2], ['budget', 1]]);
  });

  it('labels the link in singular and plural', () => {
    expect(unplacedNotesLinkLabel(1, 'windows')).toBe('1 unplaced note tagged #windows');
    expect(unplacedNotesLinkLabel(3, 'windows')).toBe('3 unplaced notes tagged #windows');
  });
});
