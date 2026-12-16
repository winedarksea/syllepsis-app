// Note Import and import review: the text preview, the bundled PDF import plugin (its file dialog
// and a preview whose items carry page ranges, like core's page_ranges::assign_page_ranges), the
// commit (with an injectable part-way failure), the duplicate check and import_batches. Commit
// stamps metadata.origin like core's app/text_import/commit_origin.rs: the batch on every note,
// and the source with each item's own pages when "Import as source" is set. Commit and
// import_batches mirror core (app/text_import/commit.rs, app/import_batches.rs); the previews and
// duplicate check are simplified to what the scenarios exercise (blank-line split, `# Heading`
// sections, wording contained in a note).
import { newBlankNote } from './noteHandlers.js';
import { normalizedWording, wordingComparison } from '../wordingComparison.js';
import { PICKED_PACK_PATH } from './packHandlers.js';

export const PDF_IMPORT_PLUGIN_ID = 'pdf-import';
export const PICKED_PDF_PATH = '/Users/reviewer/Papers/chen-2024-localization.pdf';

const PDF_IMPORT_PLUGIN = {
  id: PDF_IMPORT_PLUGIN_ID, name: 'PDF import', version: '0.1.0',
  description: 'Extracts the text of a PDF, page by page, for preview and import.',
  kind: 'import_source', languages: [], import_extensions: ['pdf'], source: 'builtin', enabled: true, can_import_here: true,
};

/** What the plugin "extracts" from the picked PDF: [title, body, first page, last page]. */
const PDF_SECTIONS = [
  ['Interaural time differences', 'Below about 1.5 kHz the auditory system compares arrival times at the two ears; differences of a few hundred microseconds shift the perceived azimuth.', 3, 4],
  ['Mounting angle and elevation cues', 'Spectral notches from the pinna carry elevation. Changing the mounting angle of the loudspeaker array moved the notch and the reported elevation with it.', 12, 12],
  ['Head shadow at high frequencies', 'Above 3 kHz the head attenuates the far ear, so level differences dominate. The effect grows with frequency and source azimuth.', 12, 13],
  ['Limits of the duplex theory', 'Neither cue resolves front-back confusions on its own; listeners rely on small head movements to break the symmetry.', 15, 15],
];

const PREVIEW_TITLE_MAX_CHARS = 60;
const HEADING_LINE = /^#{1,6}\s+(.+)$/;
const ULID_ALPHABET = '0123456789abcdefghjkmnpqrstvwxyz';
const ULID_LENGTH = 26;
// The mock's wording check is all-or-nothing, so every match reports full containment.
const FULL_CONTAINMENT = 1;
const MOCK_COMMIT_FAILURE_MESSAGE = 'disk full';

const nowIso = () => new Date().toISOString();

/** core `shortened_at_word`. */
function titleFromLine(line) {
  if (line.length <= PREVIEW_TITLE_MAX_CHARS) return line;
  return `${line.slice(0, PREVIEW_TITLE_MAX_CHARS + 1).replace(/\s+\S*$/, '').replace(/[\s.,;:]+$/, '')}…`;
}

function mintMockUlid(sequence) {
  const digits = Array.from({ length: ULID_LENGTH }, (_, position) => (
    ULID_ALPHABET[(sequence * (position + 7) + position) % ULID_ALPHABET.length]
  ));
  return digits.join('');
}

function slugOfHeading(heading) {
  return heading.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
}

/** Blank-line blocks; a `# Heading` block starts a section (a category) and is not a note. */
function previewTextImport(sourceText) {
  const items = [];
  const categories = [];
  let sectionCategory = null;
  for (const block of sourceText.split(/\n\s*\n/).map((text) => text.trim()).filter(Boolean)) {
    const heading = HEADING_LINE.exec(block);
    if (heading && !block.includes('\n')) {
      sectionCategory = slugOfHeading(heading[1]);
      categories.push({ name: sectionCategory, long_name: heading[1].trim(), heading_level: 1 });
      continue;
    }
    const firstLine = block.split('\n')[0];
    items.push({
      index: items.length,
      title: titleFromLine(firstLine),
      body: block,
      block_kind: 'paragraph',
      category_context: sectionCategory,
      intended_prior: null,
      warnings: [],
      categories: [],
      parent_index: null,
      depth: 0,
    });
  }
  return { items, categories, warnings: [], frontmatter: null };
}

function pdfPreviewItem([title, body, pageStart, pageEnd], index) {
  return {
    index, title, body, block_kind: 'paragraph', category_context: null, intended_prior: null, warnings: [],
    categories: [], parent_index: null, depth: 0, page_start: pageStart, page_end: pageEnd,
  };
}

/** The source every note of an "Import as source" commit cites; a retry passes the committed source_id. */
function committedSourceOf(origin, mintId) {
  if (!origin?.import_as_source) return null;
  const sourceDetails = origin.source;
  if (!sourceDetails?.title?.trim()) throw new Error('import as source needs a source title');
  return {
    source_id: sourceDetails.source_id || mintId(),
    title: sourceDetails.title.trim(),
    kind: sourceDetails.kind,
    ...(sourceDetails.original_filename ? { original_filename: sourceDetails.original_filename } : {}),
  };
}

function ensureCategory(book, categoryPreview, createdCategories) {
  if (book.categories.some((category) => category.name === categoryPreview.name)) return;
  book.categories.push({
    name: categoryPreview.name, long_name: categoryPreview.long_name || categoryPreview.name,
    heading_level: categoryPreview.heading_level || 1, parent: null, icon: null, hidden_in_lists: false,
  });
  createdCategories.push(categoryPreview.name);
}

/** core `ImportedNoteReviewState`: merged and trashed first (a merged note is also trashed). */
function reviewStateOf(state, note) {
  if (state.isTrashed(note.id)) return note.metadata.lifecycle?.merged_into ? 'merged' : 'trashed';
  if (note.sorted) return 'placed';
  if (note.metadata.lifecycle?.reference_only) return 'reference';
  return 'awaiting';
}

/** core's `PossibleRepeat` for a note another live note repeats (see wordingComparison.js), or null. */
function possibleRepeatOf(state, note) {
  for (const other of state.liveNotes()) {
    const wording = other.id === note.id ? null : wordingComparison(note.body, other.body);
    // Like core, the repeat is the note whose wording the other holds, not the one that holds it.
    if (!wording || normalizedWording(other.body).length < normalizedWording(note.body).length) continue;
    return {
      note_id: note.id, match_note_id: other.id, match_title: other.title,
      match_import_label: other.metadata.origin?.import_batch?.label ?? null, match_is_same_pair: false,
      relation: wording.relation, difference: wording.differences[0] ?? null,
    };
  }
  return null;
}

/** core `each_pair_once`. */
function eachPairOnce(repeats) {
  const matchOf = new Map(repeats.map((repeat) => [repeat.note_id, repeat.match_note_id]));
  return [...repeats].sort((left, right) => left.note_id.localeCompare(right.note_id))
    .map((repeat) => ({ ...repeat, match_is_same_pair: matchOf.get(repeat.match_note_id) === repeat.note_id }))
    .filter((repeat) => !repeat.match_is_same_pair || repeat.note_id < repeat.match_note_id);
}

function importBatchSummaries(state) {
  const summariesById = new Map();
  for (const note of state.book().notesById.values()) {
    const batch = note.metadata.origin?.import_batch;
    const lifecycle = note.metadata.lifecycle || {};
    if (!batch?.id || lifecycle.hidden || lifecycle.archived) continue;
    const summary = summariesById.get(batch.id) ?? {
      id: batch.id, label: '', imported_at: null, total_count: 0, reviewed_count: 0,
      reviewed: { placed_in_book: 0, kept_as_reference: 0, merged_into_another_note: 0, trashed: 0 },
      uncategorized_count: 0, possible_repeats: [],
    };
    summariesById.set(batch.id, summary);
    if (!summary.label) summary.label = (batch.label || '').trim();
    if (batch.imported_at && (!summary.imported_at || batch.imported_at < summary.imported_at)) summary.imported_at = batch.imported_at;
    summary.total_count += 1;
    const reviewState = reviewStateOf(state, note);
    if (reviewState === 'awaiting') {
      if (note.categories.length === 0) summary.uncategorized_count += 1;
      const repeat = possibleRepeatOf(state, note);
      if (repeat) summary.possible_repeats.push(repeat);
      continue;
    }
    summary.reviewed_count += 1;
    const countField = {
      placed: 'placed_in_book', reference: 'kept_as_reference', merged: 'merged_into_another_note', trashed: 'trashed',
    }[reviewState];
    summary.reviewed[countField] += 1;
  }
  return [...summariesById.values()]
    .map((summary) => ({ ...summary, possible_repeats: eachPairOnce(summary.possible_repeats) }))
    .sort((left, right) => (right.imported_at ?? '').localeCompare(left.imported_at ?? '') || right.id.localeCompare(left.id));
}

export function importHandlers(state) {
  let mintedUlidCount = 0;
  const nextMockUlid = () => mintMockUlid(++mintedUlidCount);
  return {
    preview_text_import: ({ sourceText }) => previewTextImport(sourceText),
    list_plugins: [PDF_IMPORT_PLUGIN],
    'plugin:dialog|open': ({ options }) => (/pack/i.test(options.title) ? PICKED_PACK_PATH : PICKED_PDF_PATH),
    read_import_recovery_copy: () => state.importRecoveryCopy,
    save_import_recovery_copy: ({ sourceText }) => {
      state.importRecoveryCopy = { saved_at: nowIso(), source_text: sourceText };
      return state.importRecoveryCopy.saved_at;
    },
    delete_import_recovery_copy: () => { state.importRecoveryCopy = null; },
    preview_plugin_import: () => ({ items: PDF_SECTIONS.map(pdfPreviewItem), categories: [], warnings: [], frontmatter: null }),
    suggest_text_import_categories: [],
    cancel_text_import_duplicate_checks: null,
    // A new preview or commit clears the AI split jobs; the mock book never runs any.
    clear_import_llm_jobs: null,
    check_text_import_duplicates: ({ items }) => ({
      items: items.map((item) => {
        const wording = normalizedWording(item.body);
        const matches = wording
          ? state.liveNotes()
            .filter((note) => normalizedWording(note.body).includes(wording))
            .map((note) => ({ note_id: note.id, title: note.title, lexical_containment: FULL_CONTAINMENT, semantic_similarity: null }))
          : [];
        return { item_key: item.item_key, matches, semantic_coverage: 'unavailable' };
      }),
      semantic_unavailable_reason: 'no embedding model is available for this book',
      notes_compared_by_wording_only: 0,
    }),

    /**
     * Saves items in order, like core. `state.importCommitFailure = { afterSavedCount }` (set by a
     * scenario) makes the next commit stop once that many notes are saved, as a disk error would.
     * Every request is recorded in `state.importCommitRequests` for the scenario to check.
     */
    commit_text_import: ({ request }) => {
      state.importCommitRequests.push(request);
      if (request.keep_as_reference && request.placement.kind !== 'unsorted') {
        throw new Error('imported notes cannot be both placed in the book and kept as reference; choose one');
      }
      const book = state.book();
      const failure = state.importCommitFailure;
      state.importCommitFailure = null;
      const importBatchId = request.origin?.import_batch_id || nextMockUlid();
      const source = committedSourceOf(request.origin, nextMockUlid);
      const importedAt = nowIso();
      const createdCategories = [];
      const report = {
        imported: [], imported_item_positions: [], created_categories: createdCategories,
        first_note_id: null, failure: null, import_batch_id: importBatchId, source_id: source?.source_id ?? null,
      };
      for (const [position, item] of request.items.entries()) {
        if (!item.body.trim()) continue;
        if (failure && report.imported.length >= failure.afterSavedCount) {
          report.failure = { item_position: position, message: MOCK_COMMIT_FAILURE_MESSAGE };
          break;
        }
        const categoryNames = [...new Set([item.category_context, ...item.categories].filter(Boolean))];
        for (const name of categoryNames) {
          ensureCategory(book, request.categories.find((category) => category.name === name) ?? { name }, createdCategories);
        }
        const note = newBlankNote(state.nextCreatedNoteId(), 'note', item.title);
        note.body = item.body;
        note.baseline_body = item.body;
        note.categories = categoryNames;
        note.metadata.origin = {
          import_batch: { id: importBatchId, label: request.origin?.import_batch_label || '', imported_at: importedAt },
          ...(source ? { source: { ...source, page_start: item.page_start ?? undefined, page_end: item.page_end ?? item.page_start ?? undefined } } : {}),
        };
        if (request.keep_as_reference) note.metadata.lifecycle = { reference_only: true };
        state.storeNote(note);
        report.imported.push(note.id);
        report.imported_item_positions.push(position);
        report.first_note_id ??= note.id;
      }
      return report;
    },

    import_batches: () => importBatchSummaries(state),
  };
}
