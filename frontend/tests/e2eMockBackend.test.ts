import assert from 'node:assert/strict';
import test from 'node:test';
import {
  JOURNAL_NOTE_TITLE, JOURNAL_TRIAL_COUNT, MOUNTING_ANGLE_PHRASE, SOUND_LOCALIZATION_BOOK_PATH,
  TRIALS_MENTIONING_MOUNTING_ANGLE, buildSoundLocalizationJournalBody,
} from '../e2e-mock/fixtures/books/soundLocalizationBook.js';
import { HOUSE_NOTES_BOOK_PATH } from '../e2e-mock/fixtures/books/houseNotesBook.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The mocked backend behind `npm run e2e:mock`. These pin the fixture facts scenarios assert on
// and the write paths (save, place, trash) whose state later reads must reflect.

test('sound journal has 20 trial sections and "mounting angle" only in Trials 14 and 17', () => {
  const sections = buildSoundLocalizationJournalBody().split(/^## /m).slice(1);
  assert.equal(sections.length, JOURNAL_TRIAL_COUNT);
  const trialsWithPhrase = sections
    .filter((section) => section.toLowerCase().includes(MOUNTING_ANGLE_PHRASE))
    .map((section) => Number(/^Trial (\d+)/.exec(section)?.[1]));
  assert.deepEqual(trialsWithPhrase, [...TRIALS_MENTIONING_MOUNTING_ANGLE]);
});

test('mock search finds only the journal for "mounting angle", with the phrase in the snippet', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const results = await call('search', { query: MOUNTING_ANGLE_PHRASE, filter: null, lexicalOnly: false });
  assert.deepEqual(results.hits.map((hit: { title: string }) => hit.title), [JOURNAL_NOTE_TITLE]);
  assert.ok(results.hits[0].snippet.toLowerCase().includes(MOUNTING_ANGLE_PHRASE), results.hits[0].snippet);
  assert.deepEqual(results.facets, [{ category: 'journal', count: 1 }]);
});

test('mock search keeps only notes in a filtered category, by exact name', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const results = await call('search', { query: 'elevation', filter: { categories: ['analysis'] }, lexicalOnly: false });
  assert.ok(results.hits.length > 0);
  for (const hit of results.hits as Array<{ categories: string[] }>) assert.ok(hit.categories.includes('analysis'), hit.categories.join());
  const unfiltered = await call('search', { query: 'elevation', filter: null, lexicalOnly: false });
  assert.ok(unfiltered.hits.length > results.hits.length);
});

test('mock search returns the Trial 14 and 17 passages for "mounting angle", in reading order', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const results = await call('search', { query: MOUNTING_ANGLE_PHRASE, filter: null, lexicalOnly: false });
  const passages = results.hits[0].passages as Array<{ heading: string; quote: string; match_kind: string }>;
  assert.deepEqual(passages.map((passage) => passage.heading), TRIALS_MENTIONING_MOUNTING_ANGLE.map((trial) => `Trial ${trial}`));
  const body = buildSoundLocalizationJournalBody();
  for (const passage of passages) {
    assert.equal(passage.match_kind, 'literal');
    assert.ok(body.includes(passage.quote) && passage.quote.includes(MOUNTING_ANGLE_PHRASE), passage.quote);
  }
});

test('open_book switches the served book and refuses an unknown folder', async () => {
  const { call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  assert.equal((await ready).name, 'House Notes');
  const houseTitles = (await call('list_notes')).map((note: { title: string }) => note.title);
  assert.ok(houseTitles.includes('Passive house fundamentals'));
  assert.equal((await call('open_book', { path: SOUND_LOCALIZATION_BOOK_PATH })).name, 'Sound localization');
  const soundTitles = (await call('list_notes')).map((note: { title: string }) => note.title);
  assert.ok(soundTitles.includes(JOURNAL_NOTE_TITLE) && !soundTitles.includes('Passive house fundamentals'));
  await assert.rejects(call('open_book', { path: '/nowhere' }), /Folder not found/);
});

test('update_note keeps the stored placement, counts the save and returns a copy', async () => {
  const { state, call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const stored = state.liveNotes().find((note: { title: string }) => note.title === 'Exterior shading');
  const edited = { ...(await call('get_note', { id: stored.id })), body: 'Edited body', prior: null, sorted: false };
  const saved = await call('update_note', { note: edited });
  assert.equal(saved.body, 'Edited body');
  assert.deepEqual(saved.prior, stored.prior);
  assert.equal(saved.sorted, true);
  assert.equal(state.saveCount, 1);
  saved.body = 'mutating the reply must not reach the mock state';
  assert.equal((await call('get_note', { id: stored.id })).body, 'Edited body');
});

test('create, trash and restore round-trip through the lists', async () => {
  const { state, call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const created = await call('create_note', { objectType: 'note', title: '', inheritFrom: null, options: { classification: 'todo' } });
  assert.equal(created.metadata.classification.kind, 'todo');
  assert.ok((await call('unsorted_notes')).some((note: { id: string }) => note.id === created.id));
  await call('request_deletion', { id: created.id });
  assert.deepEqual(state.trashedNoteIds, [created.id]);
  assert.ok(!(await call('list_notes')).some((note: { id: string }) => note.id === created.id));
  const restored = await call('restore_note', { id: created.id });
  assert.equal(restored.metadata.lifecycle.marked_for_deletion_at, null);
  assert.deepEqual(state.trashedNoteIds, []);
});

test('place_note after a note puts it right after that note in book_view', async () => {
  const { call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const [unplaced] = await call('unsorted_notes');
  const anchor = (await call('book_order')).find((note: { title: string }) => note.title === 'Get it right the first time');
  await call('place_note', { id: unplaced.id, target: { kind: 'after_note', after_id: anchor.id, join: 'new_paragraph' }, addCategory: null });
  const noteIds = (await call('book_view')).filter((item: { kind: string }) => item.kind === 'note').map((item: { id: string }) => item.id);
  assert.equal(noteIds[noteIds.indexOf(anchor.id) + 1], unplaced.id);
  assert.ok(!(await call('unsorted_notes')).some((note: { id: string }) => note.id === unplaced.id));
});

test('commands the wave plan requires are mocked, and an unknown command is refused', async () => {
  const { table, call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  for (const command of ['prepare_search', 'graph_analysis', 'update_note', 'create_note', 'placement_suggestions', 'task_list', 'completion_log'])
    assert.ok(Object.hasOwn(table, command), command);
  const timeline = await call('graph_analysis', { request: { mode: 'timeline' } });
  assert.equal(timeline.nodes.length, (await call('list_notes')).length);
  await assert.rejects(call('definitely_not_a_command'), /not mocked: definitely_not_a_command/);
});

test('fixture task dates are FlexDate objects, as DateMetadata types them', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const foamWedges = (await call('list_notes')).find((note: { title: string }) => note.title === 'Order replacement foam wedges');
  assert.deepEqual(foamWedges.metadata.dates.due, { date: '2026-12-16' });
  const withoutDue = (await call('list_notes')).find((note: { title: string }) => note.title === 'Response method');
  assert.equal('due' in withoutDue.metadata.dates, false);
});

test('app-shell replies carry every field their generated types require', async () => {
  const { call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const buildInfo = await call('get_build_info');
  assert.deepEqual(Object.keys(buildInfo).sort(), ['build_date', 'version']);
  assert.deepEqual((await call('get_pin_lock_status')).notes_recovered_from_stale_base, []);
});

test('a save to a trashed note is refused and does not bring it back into the lists', async () => {
  const { state, call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const created = await call('create_note', { objectType: 'note', title: '', inheritFrom: null, options: null });
  await call('request_deletion', { id: created.id });
  await assert.rejects(call('update_note', { note: { ...created, body: 'late autosave' } }), /in the Trash/);
  assert.ok(!(await call('list_notes')).some((note: { id: string }) => note.id === created.id));
  assert.deepEqual(state.trashedNoteIds, [created.id]);
  assert.equal(state.saveCount, 0);
});

test('the mock never aliases the caller\'s args: an unsaved in-place edit is not persisted', async () => {
  const { state, call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const stored = state.liveNotes().find((note: { title: string }) => note.title === 'Exterior shading');
  const draft = await call('get_note', { id: stored.id });
  await call('update_note', { note: draft });
  draft.metadata.classification.starred = true;
  draft.categories.push('budget');
  const reread = await call('get_note', { id: stored.id });
  assert.equal(reread.metadata.classification.starred, false);
  assert.deepEqual(reread.categories, ['windows']);
});

test('mock task_list mirrors core: to-dos and status notes, progress, scope "all_notes" adds the rest', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const tasks = await call('task_list', { todayDate: '2026-12-20', scope: 'tasks' });
  const elevation = tasks.find((task: { title: string }) => task.title === 'Write up the elevation bias');
  assert.deepEqual(elevation.progress, { done: 1, total: 3 });
  assert.ok(tasks.every((task: { kind: string; status: string | null }) => task.kind === 'todo' || task.status));
  const allNotes = await call('task_list', { todayDate: '2026-12-20', scope: 'all_notes' });
  assert.equal(allNotes.length, (await call('list_notes')).length);
  assert.ok(allNotes.length > tasks.length);
});

test('mock status change stamps and clears dates like core, and the completion log follows', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const meter = (await call('task_list', { todayDate: '2026-12-20' }))
    .find((task: { title: string }) => task.title === 'Calibrate SPL meter');
  const finished = (await call('set_note_workflow_status', { id: meter.id, status: 'done', todayDate: '2026-12-20' })).note;
  assert.deepEqual(finished.metadata.dates.completed, { date: '2026-12-20' });
  const log = await call('completion_log', { todayDate: '2026-12-20' });
  assert.deepEqual(log.days.map((day: { date: string }) => day.date), ['2026-12-20']);
  const reopened = (await call('set_note_workflow_status', { id: meter.id, status: 'open', todayDate: '2026-12-21' })).note;
  assert.equal('completed' in reopened.metadata.dates, false);
  assert.equal((await call('completion_log', { todayDate: '2026-12-21' })).days.length, 0);
});

test('mock undo of a reopening restores the original completion day, and refuses a stale token', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const meter = (await call('task_list', { todayDate: '2026-12-20' }))
    .find((task: { title: string }) => task.title === 'Calibrate SPL meter');
  const finished = await call('set_note_workflow_status', { id: meter.id, status: 'done', todayDate: '2026-12-20' });
  assert.equal(finished.reopening_undo_token, undefined);
  const first = await call('set_note_workflow_status', { id: meter.id, status: 'open', todayDate: '2026-12-21' });
  const restored = await call('undo_task_reopening', { noteId: meter.id, token: first.reopening_undo_token });
  assert.equal(restored.metadata.status, 'done');
  assert.deepEqual(restored.metadata.dates.completed, { date: '2026-12-20' });
  assert.notEqual(restored.metadata.task_history.at(-1).event, 'reopened');
  const second = await call('set_note_workflow_status', { id: meter.id, status: 'active', todayDate: '2026-12-21' });
  await call('set_note_workflow_status', { id: meter.id, status: 'deferred', todayDate: '2026-12-21' });
  await assert.rejects(call('undo_task_reopening', { noteId: meter.id, token: second.reopening_undo_token }), /conflict/);
});

test('mock completion log leaves archived tasks out unless asked, and marks them', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const meter = (await call('task_list', { todayDate: '2026-12-20' }))
    .find((task: { title: string }) => task.title === 'Calibrate SPL meter');
  const finished = (await call('set_note_workflow_status', { id: meter.id, status: 'done', todayDate: '2026-12-20' })).note;
  const lifecycle = { ...finished.metadata.lifecycle, archived: true };
  await call('update_note', { note: { ...finished, metadata: { ...finished.metadata, lifecycle } } });
  assert.equal((await call('completion_log', { todayDate: '2026-12-20' })).days.length, 0);
  const withArchived = await call('completion_log', { todayDate: '2026-12-20', includeArchived: true });
  assert.deepEqual(withArchived.days[0].tasks.map((task: { title: string; archived?: boolean }) => [task.title, task.archived]), [['Calibrate SPL meter', true]]);
});
