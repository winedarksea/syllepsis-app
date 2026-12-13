import assert from 'node:assert/strict';
import test from 'node:test';
import { HOUSE_NOTES_BOOK_PATH } from '../e2e-mock/fixtures/books/houseNotesBook.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The Notebox commands of the mock backend, pinned to core: "Keep as reference" leaves To place
// and the badge but survives an editor save, and bulk Add category reports every note.

type MockNote = { id: string, title: string, categories: string[], metadata: { lifecycle?: { reference_only?: boolean } } };

test('a reference-only note leaves To place and the badge, and an editor save keeps the flag', async () => {
  const { call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const [first] = await call('unsorted_notes');
  const badgeBefore = (await call('sidebar_summary')).unsorted_note_count;

  await call('set_note_reference_only', { id: first.id, referenceOnly: true });
  assert.ok(!(await call('unsorted_notes')).some((note: MockNote) => note.id === first.id));
  assert.equal((await call('sidebar_summary')).unsorted_note_count, badgeBefore - 1);

  const staleEditorCopy = { ...first, body: `${first.body} edited` };
  const saved = await call('update_note', { note: staleEditorCopy });
  assert.equal(saved.metadata.lifecycle.reference_only, true);
});

test('bulk_add_note_category reports added, already tagged and failed notes, and refuses a bad name', async () => {
  const { call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const [first, second] = await call('unsorted_notes');
  await call('add_note_category', { id: second.id, category: 'budget' });

  const report = await call('bulk_add_note_category', { ids: [first.id, second.id, 'missing'], category: 'budget' });
  assert.deepEqual(report.notes.map((entry: { outcome: { kind: string } }) => entry.outcome.kind), ['added', 'already_tagged', 'failed']);
  assert.ok(report.notes[0].note.categories.includes('budget'));
  await assert.rejects(call('bulk_add_note_category', { ids: [first.id], category: 'two words' }), /not a category name/);
});
