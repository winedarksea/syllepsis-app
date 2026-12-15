import assert from 'node:assert/strict';
import test from 'node:test';
import { HOUSE_NOTES_BOOK_PATH } from '../e2e-mock/fixtures/books/houseNotesBook.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The scripted Duplicate Review queue (scenario duplicate-review-pair-first): distinct pairs of two
// different live notes, best score first, and Keep both removes the pair like core's dismissal.

type ReviewPair = { a_id: string, b_id: string, score: number };
const SCRIPTED_PAIR_COUNT = 31;

test('a scripted duplicate queue holds distinct pairs, best first, and Keep both drops one', async () => {
  const { state, call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  assert.deepEqual(await call('duplicate_review_queue'), []);
  state.scriptDuplicateReviewQueue(SCRIPTED_PAIR_COUNT);
  const queue: ReviewPair[] = await call('duplicate_review_queue');
  assert.equal(queue.length, SCRIPTED_PAIR_COUNT);
  assert.equal(new Set(queue.map((pair) => [pair.a_id, pair.b_id].sort().join('|'))).size, SCRIPTED_PAIR_COUNT);
  assert.ok(queue.every((pair) => pair.a_id !== pair.b_id));
  assert.ok(queue.every((pair, index) => index === 0 || queue[index - 1].score >= pair.score));

  await call('dismiss_duplicate_pair', { firstId: queue[3].b_id, secondId: queue[3].a_id });
  const remaining: ReviewPair[] = await call('duplicate_review_queue');
  assert.equal(remaining.length, SCRIPTED_PAIR_COUNT - 1);
  assert.ok(!remaining.some((pair) => pair.a_id === queue[3].a_id && pair.b_id === queue[3].b_id));
});

test('mock overlap names the note that holds all of another, with byte ranges into both bodies', async () => {
  const { call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const create = (title: string, body: string) => call('create_note', { objectType: 'note', title, options: { body } });
  const held = await create('Held', 'Level the arc once.');
  const holding = await create('Holding', 'Día uno. Level the arc once. Then stop.');
  const [candidate] = await call('overlap_candidates', { id: held.id });
  assert.deepEqual([candidate.note_id, candidate.direction], [holding.id, 'query_in_candidate']);
  assert.deepEqual(candidate.matches[0].ranges, [{ byte_start: 0, byte_end: 19 }, { byte_start: 10, byte_end: 29 }]);
  assert.deepEqual(await call('overlap_candidates', { id: holding.id }), []);
});
