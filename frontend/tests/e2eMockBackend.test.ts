import assert from 'node:assert/strict';
import test from 'node:test';
import {
  JOURNAL_NOTE_TITLE, JOURNAL_TRIAL_COUNT, MOUNTING_ANGLE_PHRASE, SOUND_LOCALIZATION_BOOK_PATH,
  TRIALS_MENTIONING_MOUNTING_ANGLE, buildSoundLocalizationJournalBody,
} from '../e2e-mock/fixtures/books/soundLocalizationBook.js';
import { HOUSE_NOTES_BOOK_PATH } from '../e2e-mock/fixtures/books/houseNotesBook.js';
import { createMockBackendState } from '../e2e-mock/fixtures/mockBackendState.js';
import { createMockHandlerTable, dispatchMockCommand } from '../e2e-mock/fixtures/mockHandlerTable.js';

// The mocked backend behind `npm run e2e:mock`. These pin the fixture facts scenarios assert on
// and the write paths (save, place, trash) whose state later reads must reflect.

function openMockBook(path: string) {
  const state = createMockBackendState();
  const table = createMockHandlerTable(state);
  const call = (command: string, args: Record<string, unknown> = {}) => dispatchMockCommand(table, command, args);
  return { state, table, call, ready: call('open_book', { path }) };
}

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
  for (const command of ['prepare_search', 'graph_analysis', 'update_note', 'create_note', 'placement_suggestions'])
    assert.ok(Object.hasOwn(table, command), command);
  const kanban = await call('graph_analysis', { request: { mode: 'kanban' } });
  assert.equal(kanban.nodes.length, (await call('list_notes')).length);
  await assert.rejects(call('definitely_not_a_command'), /not mocked: definitely_not_a_command/);
});
