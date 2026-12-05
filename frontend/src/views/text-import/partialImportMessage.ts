import type { TextImportReport } from '../../types';

/** Outcome text for a commit that stopped part-way; `imported` is exactly what reached disk. */
export function partialImportMessage(report: TextImportReport): string {
  const savedCount = report.imported.length;
  const reason = report.failure?.message ?? 'unknown error';
  if (savedCount === 0) return `Nothing was imported: ${reason}`;
  return `Imported ${savedCount} note${savedCount === 1 ? '' : 's'} before the import stopped: ${reason}. The notes still in the preview were not saved; Import again to save them.`;
}
