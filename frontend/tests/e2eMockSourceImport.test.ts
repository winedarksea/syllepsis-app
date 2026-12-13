import assert from 'node:assert/strict';
import test from 'node:test';
import { SOUND_LOCALIZATION_BOOK_PATH } from '../e2e-mock/fixtures/books/soundLocalizationBook.js';
import { PDF_IMPORT_PLUGIN_ID, PICKED_PDF_PATH } from '../e2e-mock/fixtures/handlers/importHandlers.js';
import { openMockBook } from './e2eMockTestBook.ts';

// The mocked import path behind the source-import scenario: the PDF preview carries pages, a
// commit "as source" stamps each note's own pages the way core's commit_origin.rs does, and the
// mocked search applies the provenance filter.

test('mock PDF import as source stamps every note with the source and its own pages', async () => {
  const { call, ready } = openMockBook(SOUND_LOCALIZATION_BOOK_PATH);
  await ready;
  const preview = await call('preview_plugin_import', { pluginId: PDF_IMPORT_PLUGIN_ID, path: PICKED_PDF_PATH, options: {} });
  assert.ok(preview.items.every((item: { page_start: number }) => item.page_start > 0));
  const report = await call('commit_text_import', {
    request: {
      items: preview.items, categories: [], placement: { kind: 'unsorted' }, frontmatter: null,
      origin: { import_as_source: true, source: { title: 'Chen et al.', kind: 'pdf' } },
    },
  });
  assert.equal(report.imported.length, preview.items.length);
  assert.ok(report.source_id);
  const first = await call('get_note', { id: report.imported[0] });
  assert.deepEqual(
    { ...first.metadata.origin.source },
    { source_id: report.source_id, title: 'Chen et al.', kind: 'pdf', page_start: preview.items[0].page_start, page_end: preview.items[0].page_end },
  );

  const sourcesOnly = await call('search', { query: 'elevation', filter: { provenance: 'sources' }, lexicalOnly: false });
  assert.ok(sourcesOnly.hits.length > 0 && sourcesOnly.hits.every((hit: { source: unknown }) => hit.source));
  const ownOnly = await call('search', { query: 'elevation', filter: { provenance: 'own_notes' }, lexicalOnly: false });
  assert.ok(ownOnly.hits.length > 0 && ownOnly.hits.every((hit: { source: unknown }) => hit.source === null));
});
