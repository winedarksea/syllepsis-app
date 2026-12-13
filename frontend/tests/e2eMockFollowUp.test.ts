import assert from 'node:assert/strict';
import test from 'node:test';
import { SOUND_LOCALIZATION_BOOK_PATH } from '../e2e-mock/fixtures/books/soundLocalizationBook.js';
import { FOLLOW_UP_FAULTS } from '../e2e-mock/fixtures/followUpFaults.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The mocked finish_task_with_follow_up must keep core's guarantees, since the
// finish-with-follow-up scenario asserts on them: follow-up first, retry reuses, body untouched.

const TASK_TITLE = 'Write up the elevation bias';
const FOLLOW_UP_ULID = '01jf0000000000000000000001';

interface MockNote { id: string; title: string; body: string; metadata: { status?: string } }

async function openTask() {
  const book = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await book.ready;
  const task = (book.state.liveNotes() as MockNote[]).find((note) => note.title === TASK_TITLE)!;
  const request = {
    original_id: task.id,
    follow_up_ulid: FOLLOW_UP_ULID,
    follow_up_title: `Follow-up: ${TASK_TITLE}`,
    carried_items: ['Plot error by elevation'],
    new_items: ['Ask for review'],
    categories: ['analysis'],
    today_date: '2026-12-12',
  };
  const followUps = () => (book.state.liveNotes() as MockNote[]).filter((note) => note.id.endsWith(FOLLOW_UP_ULID));
  const storedTask = () => book.state.noteById(task.id) as MockNote;
  return { ...book, task, request, followUps, storedTask };
}

test('mock follow-up: a failed create changes nothing; a retry after a failed close makes one follow-up', async () => {
  const { state, call, task, request, followUps, storedTask } = await openTask();
  state.failNextWrite(FOLLOW_UP_FAULTS.createFollowUp);
  await assert.rejects(call('finish_task_with_follow_up', { request }));
  assert.equal(followUps().length, 0);
  assert.equal(storedTask().metadata.status, undefined);

  state.failNextWrite(FOLLOW_UP_FAULTS.closeOriginal);
  await assert.rejects(call('finish_task_with_follow_up', { request }), /follow-up was saved/);
  assert.equal(followUps().length, 1);
  assert.equal(storedTask().metadata.status, undefined);

  const outcome = await call('finish_task_with_follow_up', { request });
  assert.equal(outcome.reused_existing_follow_up, true);
  assert.equal(followUps().length, 1);
  assert.equal(storedTask().metadata.status, 'done');
  assert.equal(storedTask().body, task.body, 'the original keeps its items');
  assert.equal(
    followUps()[0].body,
    `- [ ] Plot error by elevation\n- [ ] Ask for review\n\nFollow-up to [${TASK_TITLE}](syllepsis://note/${task.id})\n`,
  );
});

test('mock follow-up: refuses carried items that are not unchecked in the task', async () => {
  const { call, request, followUps } = await openTask();
  await assert.rejects(call('finish_task_with_follow_up', { request: { ...request, carried_items: ['Collect trial errors'] } }));
  assert.equal(followUps().length, 0);
});

test('mock follow-up: a Cancelled task moves to Done, and a retitled retry still reuses by ulid', async () => {
  const { state, call, task, request, followUps, storedTask } = await openTask();
  state.storeNote({ ...task, metadata: { ...task.metadata, status: 'cancelled' } });

  await call('finish_task_with_follow_up', { request });
  assert.equal(storedTask().metadata.status, 'done');

  const retry = await call('finish_task_with_follow_up', { request: { ...request, follow_up_title: 'Another title' } });
  assert.equal(retry.reused_existing_follow_up, true);
  assert.equal(followUps().length, 1);
});
