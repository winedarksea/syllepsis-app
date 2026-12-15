// Wording and choices for import review progress ("8 of 23 sorted"), shared by Notebox ▸ This
// import and the "Resume review" card on Import. Progress comes from core's `import_batches`,
// which reads it from note state: sorted = placed in the book, kept as reference, merged into
// another note, or trashed (core's field is `reviewed_count`). Sorting a note says nothing about
// whether its claims hold: questions about notes are counted apart (open-questions/).

import { formatListDate } from '../../lib/formatDate';
import type { ImportBatchSummary } from '../../types';

/** Shown for an import whose label is empty (pasted text from an older build). */
const UNLABELLED_IMPORT_NAME = 'Import';

export function importBatchDisplayName(batch: ImportBatchSummary): string {
  const label = batch.label.trim() || UNLABELLED_IMPORT_NAME;
  const importedOn = formatListDate(batch.imported_at);
  return importedOn ? `${label} · ${importedOn}` : label;
}

export function importReviewProgressText(batch: ImportBatchSummary): string {
  return `${batch.reviewed_count} of ${batch.total_count} sorted`;
}

function countText(count: number, singular: string, plural: string): string {
  return `${count} ${count === 1 ? singular : plural}`;
}

/** The parts worth a glance before resuming, omitted when zero. */
export function importReviewAttentionParts(batch: ImportBatchSummary): string[] {
  const parts: string[] = [];
  if (batch.uncategorized_count > 0) parts.push(`${batch.uncategorized_count} uncategorized`);
  const repeats = batch.possible_repeat_note_ids.length;
  if (repeats > 0) parts.push(countText(repeats, 'possible repeat', 'possible repeats'));
  return parts;
}

export function importBatchIsUnfinished(batch: ImportBatchSummary): boolean {
  return batch.reviewed_count < batch.total_count;
}

/** The import "Resume review" opens: the newest one with notes still to review. */
export function importBatchToResume(batches: readonly ImportBatchSummary[]): ImportBatchSummary | null {
  return batches.find(importBatchIsUnfinished) ?? null;
}

/**
 * The batch Notebox ▸ This import shows: the chosen one while it exists, else the one to resume,
 * else the newest. Null only when the book has no imports.
 */
export function importBatchShown(
  batches: readonly ImportBatchSummary[], chosenBatchId: string | null,
): ImportBatchSummary | null {
  return batches.find((batch) => batch.id === chosenBatchId)
    ?? importBatchToResume(batches)
    ?? batches[0]
    ?? null;
}
