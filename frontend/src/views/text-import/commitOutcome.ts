import type { TextImportReport } from '../../types';

function noteCountText(count: number): string {
  return `${count} note${count === 1 ? '' : 's'}`;
}

/** Outcome text for a commit that stopped part-way; `imported` is exactly what reached disk. */
export function partialImportMessage(report: TextImportReport): string {
  const savedCount = report.imported.length;
  const reason = report.failure?.message ?? 'unknown error';
  if (savedCount === 0) return `Nothing was imported: ${reason}`;
  return `Imported ${noteCountText(savedCount)} before the import stopped: ${reason}. The notes still in the preview were not saved; Import again to save them.`;
}

/**
 * Shown under the locked Import button when a part-way failure's saved positions could not be
 * traced back to the preview: nothing can be removed safely, so a retry could save notes twice.
 */
export function unmatchedPartialCommitLockReason(report: TextImportReport): string {
  const savedCount = report.imported.length;
  return `${noteCountText(savedCount)} ${savedCount === 1 ? 'was' : 'were'} saved, but the import report could not be matched to this preview. Check which notes now exist before re-running the preview and importing again.`;
}
