import assert from 'node:assert/strict';
import test from 'node:test';
import { HOUSE_NOTES_BOOK_PATH } from '../e2e-mock/fixtures/books/houseNotesBook.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The mocked Note Import and import review behind the resumable-import scenarios: a part-way
// commit saves exactly the notes before the failure, a retry joins the same batch, and
// import_batches derives review progress from note state like core.

const SOURCE_TEXT = '# Trials\n\nFirst trial notes.\n\nSecond trial notes.\n\nThird trial notes.';

test('a commit set to fail after one note saves only that note and reports the failed position', async () => {
  const { state, call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const preview = await call('preview_text_import', { sourceText: SOURCE_TEXT, options: {} });
  assert.deepEqual(preview.items.map((item: { category_context: string }) => item.category_context), ['trials', 'trials', 'trials']);
  state.importCommitFailure = { afterSavedCount: 1 };
  const report = await call('commit_text_import', {
    request: { items: preview.items, categories: preview.categories, placement: { kind: 'unsorted' }, frontmatter: null },
  });
  assert.equal(report.imported.length, 1);
  assert.deepEqual(report.imported_item_positions, [0]);
  assert.equal(report.failure.item_position, 1);

  const retry = await call('commit_text_import', {
    request: {
      items: preview.items.slice(1), categories: preview.categories, placement: { kind: 'unsorted' }, frontmatter: null,
      origin: { import_batch_id: report.import_batch_id, import_batch_label: 'trials.md' },
    },
  });
  assert.equal(retry.import_batch_id, report.import_batch_id);
  const [batch] = await call('import_batches');
  assert.equal(batch.total_count, 3);
  assert.equal(batch.reviewed_count, 0);
});

test('import_batches counts kept-as-reference and trashed notes as reviewed, and flags repeats', async () => {
  const { call, ready } = openMockBook(HOUSE_NOTES_BOOK_PATH);
  await ready;
  const preview = await call('preview_text_import', { sourceText: SOURCE_TEXT, options: {} });
  const report = await call('commit_text_import', {
    request: { items: [...preview.items, preview.items[0]], categories: preview.categories, placement: { kind: 'unsorted' }, frontmatter: null },
  });
  const [first, second, third, repeat] = report.imported;
  await call('set_note_reference_only', { id: second, referenceOnly: true });
  await call('request_deletion', { id: third });
  const [batch] = await call('import_batches');
  assert.equal(batch.total_count, 4);
  assert.equal(batch.reviewed_count, 2);
  assert.deepEqual(batch.reviewed, { placed_in_book: 0, kept_as_reference: 1, merged_into_another_note: 0, trashed: 1 });
  // The first note and its exact repeat each contain the other's wording: one pair, listed once.
  assert.deepEqual(batch.possible_repeats.map(({ note_id, match_note_id }) => [note_id, match_note_id].sort()), [[first, repeat].sort()]);
  assert.equal(batch.possible_repeats[0].match_is_same_pair, true);
  assert.equal(batch.uncategorized_count, 0);
});
