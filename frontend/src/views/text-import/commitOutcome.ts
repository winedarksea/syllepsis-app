import type { TextImportReport } from '../../types';
import type { ImportCommitEntry } from './assembleImportCommitItems';

function noteCountText(count: number): string {
  return `${count} note${count === 1 ? '' : 's'}`;
}

/**
 * True when a part-way failure leaves the preview locked. With an AI split in the payload, the
 * reset that removing saved items forces would bring the deterministic originals of AI-chosen
 * chunks back, so a retry would save their text a second time next to the saved AI proposals.
 */
export function partialCommitLocksPreview(report: TextImportReport, commitEntries: ImportCommitEntry[]): boolean {
  if (!report.failure || report.imported.length === 0) return false;
  return commitEntries.some((entry) => entry.source.kind === 'ai_proposal');
}

/** Splits saved payload entries into preview item keys and AI proposal coordinates. */
export function partitionSavedCommitEntries(savedEntries: ImportCommitEntry[]): {
  savedItemKeys: Set<string>;
  savedProposals: { chunkIndex: number; proposalIndex: number }[];
} {
  const savedItemKeys = new Set<string>();
  const savedProposals: { chunkIndex: number; proposalIndex: number }[] = [];
  savedEntries.forEach(({ source }) => {
    if (source.kind === 'editable_item') {
      savedItemKeys.add(source.preview_item_key);
    } else {
      savedProposals.push({ chunkIndex: source.chunk_index, proposalIndex: source.proposal_index });
    }
  });
  return { savedItemKeys, savedProposals };
}

/** Outcome text for a commit that stopped part-way; `imported` is exactly what reached disk. */
export function partialImportMessage(report: TextImportReport): string {
  const savedCount = report.imported.length;
  const reason = report.failure?.message ?? 'unknown error';
  if (savedCount === 0) return `Nothing was imported: ${reason}`;
  return `Imported ${noteCountText(savedCount)} before the import stopped: ${reason}. The notes still in the preview were not saved; Import again to save them.`;
}

/** Outcome text for a locked part-way failure: the saved notes stay in the preview, nothing is removed. */
export function lockedPartialImportMessage(report: TextImportReport): string {
  const reason = report.failure?.message ?? 'unknown error';
  return `Imported ${noteCountText(report.imported.length)} before the import stopped: ${reason}.`;
}

/** Shown under the locked Import button after a locked part-way failure. */
export function lockedPartialCommitReason(report: TextImportReport): string {
  return `${noteCountText(report.imported.length)} from this preview ${report.imported.length === 1 ? 'was' : 'were'} saved. Re-run the preview before importing the rest, so no note is saved twice.`;
}
