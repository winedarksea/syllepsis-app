// Note Import: the bundled PDF import plugin, the file dialog it opens, its preview (items carry
// page ranges, like core's page_ranges::assign_page_ranges) and the commit, which stamps
// metadata.origin the way core's app/text_import/commit_origin.rs does: the batch on every note,
// and the source with each item's own pages when "Import as source" is set.

export const PDF_IMPORT_PLUGIN_ID = 'pdf-import';
export const PICKED_PDF_PATH = '/Users/reviewer/Papers/chen-2024-localization.pdf';

const PDF_IMPORT_PLUGIN = {
  id: PDF_IMPORT_PLUGIN_ID, name: 'PDF import', version: '0.1.0',
  description: 'Extracts the text of a PDF, page by page, for preview and import.',
  kind: 'import_source', languages: [], import_extensions: ['pdf'], source: 'builtin', enabled: true,
};

/** What the plugin "extracts" from the picked PDF: [title, body, first page, last page]. */
const PDF_SECTIONS = [
  ['Interaural time differences', 'Below about 1.5 kHz the auditory system compares arrival times at the two ears; differences of a few hundred microseconds shift the perceived azimuth.', 3, 4],
  ['Mounting angle and elevation cues', 'Spectral notches from the pinna carry elevation. Changing the mounting angle of the loudspeaker array moved the notch and the reported elevation with it.', 12, 12],
  ['Head shadow at high frequencies', 'Above 3 kHz the head attenuates the far ear, so level differences dominate. The effect grows with frequency and source azimuth.', 12, 13],
  ['Limits of the duplex theory', 'Neither cue resolves front-back confusions on its own; listeners rely on small head movements to break the symmetry.', 15, 15],
];

/** Core ids are ulids; the mock counts up in the same 26-character shape. */
const MOCK_ULID_PREFIX = '01jf3k6w';
const MOCK_ULID_LENGTH = 26;
const mockUlid = (sequence) => `${MOCK_ULID_PREFIX}${String(sequence).padStart(MOCK_ULID_LENGTH - MOCK_ULID_PREFIX.length, '0')}`;

function previewItem([title, body, pageStart, pageEnd], index) {
  return {
    index, title, body, block_kind: 'paragraph', category_context: null, intended_prior: null, warnings: [],
    categories: [], parent_index: null, depth: 0, page_start: pageStart, page_end: pageEnd,
  };
}

const nowIso = () => new Date().toISOString();

export function importHandlers(state) {
  let mintedIdCount = 0;
  const nextMockUlid = () => mockUlid(++mintedIdCount);

  const commitTextImport = ({ request }) => {
    const origin = request.origin ?? {};
    const batch = { id: origin.import_batch_id || nextMockUlid(), label: origin.import_batch_label || '', imported_at: nowIso() };
    const sourceDetails = origin.import_as_source ? origin.source : null;
    if (origin.import_as_source && !sourceDetails?.title?.trim()) throw new Error('import as source needs a source title');
    const source = sourceDetails ? {
      source_id: sourceDetails.source_id || nextMockUlid(),
      title: sourceDetails.title.trim(),
      kind: sourceDetails.kind,
      ...(sourceDetails.original_filename ? { original_filename: sourceDetails.original_filename } : {}),
    } : null;
    const imported = [];
    const importedPositions = [];
    request.items.forEach((item, position) => {
      if (!item.body.trim()) return;
      const createdAt = nowIso();
      const note = state.storeNote({
        id: state.nextCreatedNoteId(), type: 'note', title: item.title, summary: '', body: item.body,
        categories: [...new Set([item.category_context, ...item.categories].filter(Boolean))],
        prior: null, location: null, asset: null, commentary: null, sorted: false,
        metadata: {
          classification: {
            kind: 'note', basis: 'none', checkability: 'none', stability: 'evolving',
            priority: 'standard', starred: false, stylistic_elements: [],
          },
          dates: { created: createdAt, updated: createdAt },
          origin: {
            import_batch: batch,
            ...(source ? { source: { ...source, page_start: item.page_start ?? undefined, page_end: item.page_end ?? item.page_start ?? undefined } } : {}),
          },
        },
        baseline_body: item.body, pin_locked: false, unlocked: false, hidden_by_categories: [],
      });
      imported.push(note.id);
      importedPositions.push(position);
    });
    return {
      imported, imported_item_positions: importedPositions, created_categories: [], first_note_id: imported[0] ?? null,
      failure: null, import_batch_id: batch.id, source_id: source?.source_id ?? null,
    };
  };

  return {
    list_plugins: [PDF_IMPORT_PLUGIN],
    'plugin:dialog|open': PICKED_PDF_PATH,
    preview_plugin_import: () => ({ items: PDF_SECTIONS.map(previewItem), categories: [], warnings: [], frontmatter: null }),
    commit_text_import: commitTextImport,
    // No repeats: every item is new to the book.
    check_text_import_duplicates: { items: [], semantic_unavailable_reason: null, notes_compared_by_wording_only: 0 },
    cancel_text_import_duplicate_checks: null,
    clear_import_llm_jobs: null,
    suggest_text_import_categories: [],
  };
}

