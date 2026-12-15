import assert from 'node:assert/strict';
import test from 'node:test';
import { SOUND_LOCALIZATION_BOOK_PATH } from '../e2e-mock/fixtures/books/soundLocalizationBook.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The mocked commands UI scenarios rely on to behave like core: create with categories and a body,
// checklist progress in previews, revision-checked ticks, handoff records, reference-only imports
// and open questions.

const TODAY = '2026-12-12';
const TWO_IDENTICAL_ITEMS = '- [x] Call lab\n- [ ] Call lab\n- [ ] Call lab\n';

async function openBook() {
  const book = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await book.ready;
  const createTask = (title: string, body: string) => book.call('create_note', {
    objectType: 'note', title, inheritFrom: null, options: { classification: 'todo', categories: ['analysis'], body },
  });
  return { ...book, createTask };
}

const followUpRequest = (originalId: string, overrides: Record<string, unknown> = {}) => ({
  original_id: originalId, follow_up_ulid: '01jf0000000000000000000002', follow_up_title: 'Next',
  carried_items: [], new_items: [], categories: [], today_date: TODAY, ...overrides,
});

test('mock create_note files and fills a note in one step, or creates nothing', async () => {
  const { state, call, createTask } = await openBook();
  const created = await createTask('Plan', 'Body');
  assert.deepEqual(created.categories, ['analysis']);
  assert.equal(created.body, 'Body');
  const countBefore = state.liveNotes().length;
  await assert.rejects(
    call('create_note', { objectType: 'note', title: 'X', options: { categories: ['no-such'] } }),
    /there is no category #no-such in this book/,
  );
  assert.equal(state.liveNotes().length, countBefore);
});

test('mock previews and task entries carry progress and the next open item from the whole body', async () => {
  const { call, createTask } = await openBook();
  const note = await createTask('Long', `${'Long text. '.repeat(40)}\n- [x] a\n- [-] b\n- [ ] \n- [ ] c\n`);
  const preview = (await call('list_notes', { bodyPreview: true })).find((each: { id: string }) => each.id === note.id);
  assert.equal(preview.body_is_preview, true);
  assert.deepEqual(preview.checklist, { done: 1, total: 3, next_open_item: 'c' });
  const entry = (await call('task_list', { todayDate: TODAY })).find((each: { id: string }) => each.id === note.id);
  assert.deepEqual([entry.progress, entry.next_open_item], [{ done: 1, total: 3 }, 'c']);
});

test('mock checklists leave comments out of rows, counts and indexes', async () => {
  const { call, createTask } = await openBook();
  const note = await createTask('Commented', '%%\n- [ ] private\n%%\n- [ ] call %%about pay%% lab ||answer||\n');
  const entry = (await call('task_list', { todayDate: TODAY })).find((each: { id: string }) => each.id === note.id);
  assert.deepEqual([entry.progress, entry.next_open_item], [{ done: 0, total: 1 }, 'call lab …']);
  const { revision } = await call('note_checklist', { noteId: note.id });
  const saved = await call('set_checklist_item_checked', { noteId: note.id, itemIndex: 0, checked: true, expectedRevision: revision });
  assert.equal(saved.note.body, '%%\n- [ ] private\n%%\n- [x] call %%about pay%% lab ||answer||\n');
});

test('mock ticks tell identical labels apart and refuse a changed checklist', async () => {
  const { call, createTask } = await openBook();
  const note = await createTask('Calls', TWO_IDENTICAL_ITEMS);
  const { revision } = await call('note_checklist', { noteId: note.id });
  const tick = { noteId: note.id, itemIndex: 2, checked: true, expectedRevision: revision };
  const saved = await call('set_checklist_item_checked', tick);
  assert.equal(saved.note.body, '- [x] Call lab\n- [ ] Call lab\n- [x] Call lab\n');
  assert.equal(saved.note.metadata.status, undefined);
  await assert.rejects(call('set_checklist_item_checked', { ...tick, itemIndex: 1 }), (error: Record<string, unknown>) => {
    assert.equal(error.kind, 'stale_checklist');
    assert.deepEqual(error.current_checklist, saved.checklist);
    return true;
  });
});

test('mock handoff counts identical labels, survives an editor save and is marked when reopened', async () => {
  const { call, createTask } = await openBook();
  const task = await createTask('Calls', TWO_IDENTICAL_ITEMS);
  const { original, follow_up: followUp } = await call('finish_task_with_follow_up', {
    request: followUpRequest(task.id, { carried_items: ['Call lab'], new_items: ['Write up'] }),
  });
  const record = {
    follow_up_id: followUp.id, handed_off_on: TODAY, completed_count: 1, carried_count: 1, new_count: 1, left_behind_count: 1,
  };
  assert.deepEqual(original.metadata.handoff.handed_off_to, [record]);
  assert.deepEqual(followUp.metadata.handoff.continues, {
    original_id: task.id, created_on: TODAY, copied_count: 1, new_count: 1,
  });

  const { handoff: _dropped, ...metadataWithoutHandoff } = original.metadata;
  await call('update_note', { note: { ...original, metadata: { ...metadataWithoutHandoff, status: 'open' } } });
  const entries = await call('task_list', { todayDate: TODAY });
  const entryOf = (id: string) => entries.find((entry: { id: string }) => entry.id === id);
  assert.deepEqual(entryOf(task.id).handoff, { ...record, reopened: true });
  assert.equal(entryOf(task.id).completed, null);
  assert.equal(entryOf(followUp.id).continues.original_id, task.id);
});

test('mock follow-up works for a task with nothing open when there is new work', async () => {
  const { call, createTask } = await openBook();
  const task = await createTask('All done', '- [x] one\n');
  await assert.rejects(call('finish_task_with_follow_up', { request: followUpRequest(task.id) }), /at least one item/);
  const { original } = await call('finish_task_with_follow_up', { request: followUpRequest(task.id, { new_items: ['two'] }) });
  assert.equal(original.metadata.handoff.handed_off_to[0].left_behind_count, 0);
});

test('mock import keeps notes as reference only when they are not placed', async () => {
  const { state, call } = await openBook();
  const { items, categories } = await call('preview_text_import', { sourceText: 'One.\n\nTwo.', options: {} });
  const request = { items, categories, placement: { kind: 'unsorted' }, frontmatter: null, keep_as_reference: true };
  await assert.rejects(call('commit_text_import', { request: { ...request, placement: { kind: 'end_of_book' } } }), /choose one/);
  const report = await call('commit_text_import', { request });
  assert.ok(report.imported.every((id: string) => state.noteById(id).metadata.lifecycle.reference_only));
  const batch = (await call('import_batches')).find((each: { id: string }) => each.id === report.import_batch_id);
  assert.equal(batch.reviewed.kept_as_reference, 2);
});

test('mock open questions round trip, follow a merge and vanish with a trashed note', async () => {
  const { state, call } = await openBook();
  const [first, second, third] = state.liveNotes().map((note: { id: string }) => note.id);
  const request = { first: { note_id: first, heading_slug: 'trial-14' }, second: { note_id: second }, text: ' Which angle? ' };
  await assert.rejects(call('create_open_question', { request: { ...request, text: ' ' } }));
  await assert.rejects(call('create_open_question', { request: { ...request, second: { note_id: first } } }));
  const created = await call('create_open_question', { request });
  assert.equal(created.text, 'Which angle?');
  const resolved = await call('resolve_open_question', { id: created.id });
  assert.equal((await call('resolve_open_question', { id: created.id })).resolved_at, resolved.resolved_at);
  assert.equal((await call('reopen_open_question', { id: created.id })).resolved_at, null);
  assert.equal((await call('update_open_question_text', { id: created.id, text: 'Which one?' })).text, 'Which one?');

  state.mergeNoteInto(second, third);
  const [followed] = await call('list_open_questions');
  assert.deepEqual([followed.second.note_id, followed.second.merged_from_note_id], [third, second]);

  await call('request_deletion', { id: first });
  assert.deepEqual(await call('list_open_questions'), []);
  await assert.rejects(call('delete_open_question', { id: created.id }), /there is no open question/);
  await call('restore_note', { id: first });
  await call('delete_open_question', { id: created.id });
  assert.deepEqual(await call('list_open_questions'), []);
});

test('mock create_note keeps the classification starter when no body is given', async () => {
  const { call } = await openBook();
  const create = (options: Record<string, unknown>) => call('create_note', { objectType: 'note', title: '', options });
  const todo = await create({ classification: 'todo' });
  assert.deepEqual([todo.body, todo.baseline_body], ['- [ ] ', '- [ ] ']);
  assert.equal((await create({ classification: 'todo', body: '' })).body, '');
  assert.equal((await call('create_note', { objectType: 'note', title: 'Plain' })).body, '');
});

test('mock create_note says which categories hide the new note', async () => {
  const { state, createTask } = await openBook();
  assert.deepEqual((await createTask('Shown', '')).hidden_by_categories, []);
  state.book().categories.find((category: { name: string }) => category.name === 'analysis').hide_tagged_notes = true;
  assert.deepEqual((await createTask('Hidden', '')).hidden_by_categories, ['analysis']);
});

test('mock lock and purge delete the questions about a note, over any number of merges', async () => {
  const { state, call } = await openBook();
  const [first, second, middle, last] = state.liveNotes().map((note: { id: string }) => note.id);
  const ask = (secondId: string) => call('create_open_question', {
    request: { first: { note_id: first }, second: { note_id: secondId }, text: 'Which?' },
  });
  await ask(second);
  await ask(last);
  state.mergeNoteInto(second, middle);
  state.mergeNoteInto(middle, last);
  await call('set_note_pin_locked', { id: middle, locked: true });
  assert.equal(state.openQuestions.length, 1);

  await call('request_deletion', { id: last });
  assert.equal(state.openQuestions.length, 1, 'kept while the note can be restored');
  assert.deepEqual((await call('purge_all_trash')).purged, [last]);
  assert.equal(state.openQuestions.length, 0);
});
