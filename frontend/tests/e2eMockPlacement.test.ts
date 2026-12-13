import assert from 'node:assert/strict';
import test from 'node:test';
import { HOUSE_NOTES_BOOK_PATH } from '../e2e-mock/fixtures/books/houseNotesBook.js';
import { buildPriorEdges } from '../e2e-mock/fixtures/handlers/graphHandlers.js';
import { openMockBook } from './e2eMockTestBook.ts';

// Placement, removal and graph prior edges in the mock backend, pinned to core's rules so a
// scenario that moves notes sees the same Book View and Graph the real backend would produce.

type NoteSummary = { id: string, title: string };
type BookViewItem = { kind: string, id?: string };

async function houseNotesWithChain() {
  const mock = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await mock.ready;
  const byTitle = (title: string) => mock.state.liveNotes().find((note: NoteSummary) => note.title === title);
  const anchor = byTitle('Function over form');
  const [first, second] = await mock.call('unsorted_notes');
  // anchor → first → second: a chain of notes placed after notes.
  await mock.call('place_note', { id: first.id, target: { kind: 'after_note', after_id: anchor.id, join: 'new_paragraph' }, addCategory: null });
  await mock.call('place_note', { id: second.id, target: { kind: 'after_note', after_id: first.id, join: 'new_paragraph' }, addCategory: null });
  const bookNoteIds = async () => (await mock.call('book_view'))
    .filter((item: BookViewItem) => item.kind === 'note').map((item: BookViewItem) => item.id);
  return { ...mock, byTitle, anchor, first, second, bookNoteIds };
}

test('placement_targets leaves out the note itself and every note placed after it', async () => {
  const { call, anchor, first, second } = await houseNotesWithChain();
  const targetIds = (await call('placement_targets', { id: first.id })).map((target: NoteSummary) => target.id);
  assert.ok(targetIds.includes(anchor.id));
  assert.ok(!targetIds.includes(first.id) && !targetIds.includes(second.id));
  await assert.rejects(call('placement_targets', { id: 'missing' }), /Note not found/);
});

test('prior edges follow each note\'s prior note, never category priors', async () => {
  const { call, anchor, first, second } = await houseNotesWithChain();
  const { prior_edges: priorEdges } = await call('graph_analysis', { request: { mode: 'graph' } });
  assert.deepEqual(priorEdges, [{ source: first.id, target: anchor.id }, { source: second.id, target: first.id }]);
  assert.deepEqual(buildPriorEdges([{ id: 'a', prior: null }, { id: 'b', prior: null }]), []);
  assert.deepEqual(buildPriorEdges([{ id: 'b', prior: { target: { note: 'gone' } } }]), []);
});

test('removing only this note re-attaches its follower to the note before it', async () => {
  const { call, state, anchor, first, second, bookNoteIds } = await houseNotesWithChain();
  const preview = await call('preview_note_removal', { id: first.id, scope: 'only_this_note' });
  assert.deepEqual(preview.leaving_book.map((note: NoteSummary) => note.id), [first.id]);
  assert.deepEqual(preview.reattached.map((entry: { note: NoteSummary, now_after: NoteSummary }) => [entry.note.id, entry.now_after.id]), [[second.id, anchor.id]]);
  const removal = await call('remove_note_from_book', { id: first.id, scope: 'only_this_note' });
  assert.deepEqual(removal.removed_note_ids, [first.id]);
  const ids = await bookNoteIds();
  assert.equal(ids[ids.indexOf(anchor.id) + 1], second.id);
  assert.ok(!ids.includes(first.id));
  assert.equal(state.noteById(second.id).prior.target.note, anchor.id);
});

test('removing this note and the following ones takes the rest of its chapter out', async () => {
  const { call, byTitle, anchor, first, second, bookNoteIds } = await houseNotesWithChain();
  const lastPrinciple = byTitle('Private spaces can be small');
  const preview = await call('preview_note_removal', { id: first.id, scope: 'this_note_and_following_in_chapter' });
  const leavingIds = preview.leaving_book.map((note: NoteSummary) => note.id);
  assert.ok(leavingIds[0] === first.id && leavingIds.includes(second.id) && leavingIds.includes(lastPrinciple.id), leavingIds.join(','));
  assert.ok(!leavingIds.includes(anchor.id));
  const removal = await call('remove_note_from_book', { id: first.id, scope: 'this_note_and_following_in_chapter' });
  assert.deepEqual(removal.removed_note_ids, leavingIds);
  const ids = await bookNoteIds();
  assert.ok(ids.includes(anchor.id) && leavingIds.every((id: string) => !ids.includes(id)));
});

test('removing a note that is not in the book is refused, in the preview as a reason', async () => {
  const { call } = await houseNotesWithChain();
  const [loose] = await call('unsorted_notes');
  const preview = await call('preview_note_removal', { id: loose.id, scope: 'only_this_note' });
  assert.match(preview.refusal_reason, /not in the book/);
  await assert.rejects(call('remove_note_from_book', { id: loose.id, scope: 'only_this_note' }), /not in the book/);
});

test('placing after a note re-points that note\'s followers to the placed note, as core does', async () => {
  const { call, state, anchor, first, second, bookNoteIds } = await houseNotesWithChain();
  const [third] = await call('unsorted_notes');
  const preview = await call('preview_note_placement', { id: third.id, target: { kind: 'after_note', after_id: anchor.id, join: 'new_paragraph' }, addCategory: null });
  assert.deepEqual([preview.previous.id, preview.next.id], [anchor.id, first.id]);
  assert.deepEqual(preview.newly_following.map((note: NoteSummary) => note.id), [first.id]);
  const result = await call('place_note', { id: third.id, target: { kind: 'after_note', after_id: anchor.id, join: 'new_paragraph' }, addCategory: null });
  assert.deepEqual(result.repositioned_note_ids, [first.id]);
  assert.equal(state.noteById(first.id).prior.target.note, third.id);
  const ids = await bookNoteIds();
  assert.deepEqual(ids.slice(ids.indexOf(anchor.id), ids.indexOf(anchor.id) + 4), [anchor.id, third.id, first.id, second.id]);
});

test('placing a note after one of its own followers is refused, in the preview as a reason', async () => {
  const { call, first, second, bookNoteIds } = await houseNotesWithChain();
  const target = { kind: 'after_note', after_id: second.id, join: 'new_paragraph' };
  const before = await bookNoteIds();
  const preview = await call('preview_note_placement', { id: first.id, target, addCategory: null });
  assert.match(preview.refusal_reason, /order would loop/);
  await assert.rejects(call('place_note', { id: first.id, target, addCategory: null }), /order would loop/);
  assert.deepEqual(await bookNoteIds(), before);
});
