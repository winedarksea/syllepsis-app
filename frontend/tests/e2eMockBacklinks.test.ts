import assert from 'node:assert/strict';
import test from 'node:test';
import { SOUND_LOCALIZATION_BOOK_PATH } from '../e2e-mock/fixtures/books/soundLocalizationBook.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The mocked `note_backlinks` behind the editor rail's "Linked from": links and legacy mentions
// count, a rename is followed (links key on the ulid tail), and a note never lists itself.

function noteTitled(state: ReturnType<typeof openMockBook>['state'], title: string) {
  return state.liveNotes().find((note: { title: string }) => note.title === title);
}

test('mock backlinks list linking and mentioning notes, follow renames and skip the note itself', async () => {
  const { state, call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const method = noteTitled(state, 'Response method');
  const hypothesis = noteTitled(state, 'Elevation bias hypothesis');
  const geometry = noteTitled(state, 'Speaker arc geometry');
  hypothesis.body = `Compare with [the wand](syllepsis://note/${method.id}#setup).`;
  geometry.body = `See @${method.id} for pointing.`;
  method.body = `[self](syllepsis://note/${method.id})`;

  const renamedId = state.renameNoteKeepingUlid(method.id, 'Pointing method');
  const backlinks = await call('note_backlinks', { id: renamedId });

  assert.deepEqual(backlinks, [
    { note_id: hypothesis.id, title: 'Elevation bias hypothesis', excerpt: 'Compare with the wand.' },
    { note_id: geometry.id, title: 'Speaker arc geometry', excerpt: `See @${method.id} for pointing.` },
  ]);
});

test('mock enqueue answers a queued job for the asked task', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const job = await call('enqueue_llm_job', { request: { target_note_id: 'n1', task: 'fact_check' } });
  assert.equal(job.status, 'queued');
  assert.equal(job.task, 'fact_check');
});
