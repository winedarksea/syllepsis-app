// What a commit did, as plain data: the recovery panel reads it, and a view that was closed while
// the commit ran applies it to its stashed draft on return (see importDraftStash).

import { describeError } from '../../lib/describeError';
import type { TextImportFrontmatter, TextImportReport } from '../../types';
import {
  savedCommitEntriesFor,
  type ImportCommitEntry,
  type ImportCommitSelection,
} from './assembleImportCommitItems';
import { remainingItemsAfterPartialCommit } from './partialCommitRemainder';
import type { EditableImportItem } from './previewItemKeys';

export const COMMIT_SUCCEEDED_LOCK_REASON =
  'These notes were imported. Re-run the preview to import again.';

/** Placeholder generation for remainder keys; the view re-keys them when it applies the outcome. */
const REMAINDER_KEY_GENERATION_PLACEHOLDER = 0;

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

/** `importBatchId` names the import the saved notes were filed under, for "Review imported notes"
 * (Notebox ▸ This import); null when nothing was saved. */
export type ImportRecoveryState =
  | { kind: 'imported'; importedCount: number; firstNoteId: string | null; importBatchId: string | null }
  /** Stopped part-way. Counts are payload items: saved (now out of the preview), the failed one
   * plus skipped blanks before it (needs retry), and those never attempted (waiting). */
  | {
    kind: 'stopped'; savedCount: number; needsRetryCount: number; waitingCount: number; message: string;
    firstNoteId: string | null; importBatchId: string | null;
  }
  /** The command failed before writing anything; the preview is unchanged. */
  | { kind: 'not_saved'; message: string }
  /** Notes were saved but the report could not be traced back to the preview, so Import locks. */
  | { kind: 'unmatched'; message: string; firstNoteId: string | null; importBatchId: string | null };

export interface ImportCommitOutcome {
  recovery: ImportRecoveryState;
  /** The unsaved remainder that replaces the preview; null keeps the preview as it is. */
  remainingItems: EditableImportItem[] | null;
  commitLockReason: string | null;
  /** Ids of the notes this commit saved (empty when it saved none). */
  savedNoteIds: string[];
  /** The source the saved notes cite, so a retry of the remainder joins it; null when nothing was
   * saved or it was not imported as a source. (The batch id travels in `recovery`.) */
  savedUnderSourceId: string | null;
}

/** The commit-time view of the preview; outcomes resolve against this, never later edits. */
export interface ImportCommitSnapshot {
  selection: ImportCommitSelection;
  sentEntries: ImportCommitEntry[];
}

/** True when the commit put at least one note on disk, whatever else happened. */
export function outcomeSavedAnyNote(outcome: ImportCommitOutcome): boolean {
  const { recovery } = outcome;
  if (recovery.kind === 'imported') return recovery.importedCount > 0;
  if (recovery.kind === 'stopped') return recovery.savedCount > 0;
  return recovery.kind === 'unmatched';
}

/**
 * The frontmatter to send with one Import attempt. The backend gives the file's status and
 * aliases to the first note it saves in a request, so once an earlier attempt saved a note, a
 * retry drops them: otherwise the retry's first note would also be labelled with the file's
 * aliases and status. Tags and dates still go to every note, so the rest is always sent.
 */
export function frontmatterForCommitAttempt(
  frontmatter: TextImportFrontmatter | null,
  fileLevelFrontmatterAlreadySaved: boolean,
): TextImportFrontmatter | null {
  if (!frontmatter || !fileLevelFrontmatterAlreadySaved) return frontmatter;
  return { ...frontmatter, status: null, aliases: [] };
}

export function outcomeForRejectedCommit(error: unknown): ImportCommitOutcome {
  return {
    recovery: { kind: 'not_saved', message: describeError(error).summary },
    remainingItems: null,
    commitLockReason: null,
    savedNoteIds: [],
    savedUnderSourceId: null,
  };
}

/** The batch to review, once the report says something was saved under it. */
function reviewableBatchId(report: TextImportReport): string | null {
  return report.imported.length > 0 ? report.import_batch_id : null;
}

/** The source the saved notes cite; a source no saved note cites is not worth reusing. */
function savedUnderSourceIdOf(report: TextImportReport): string | null {
  return report.imported.length > 0 ? report.source_id : null;
}

export function outcomeForCommitReport(report: TextImportReport, snapshot: ImportCommitSnapshot): ImportCommitOutcome {
  const { failure } = report;
  if (!failure) {
    return {
      recovery: {
        kind: 'imported',
        importedCount: report.imported.length,
        firstNoteId: report.first_note_id,
        importBatchId: reviewableBatchId(report),
      },
      remainingItems: null,
      // Every item is on disk; another Import of this preview would duplicate all of them.
      commitLockReason: COMMIT_SUCCEEDED_LOCK_REASON,
      savedNoteIds: report.imported,
      savedUnderSourceId: savedUnderSourceIdOf(report),
    };
  }
  const savedPositions = new Set(report.imported_item_positions);
  let needsRetryCount = 0;
  for (let position = 0; position <= failure.item_position && position < snapshot.sentEntries.length; position += 1) {
    if (!savedPositions.has(position)) needsRetryCount += 1;
  }
  const stopped: ImportRecoveryState = {
    kind: 'stopped',
    savedCount: report.imported.length,
    needsRetryCount,
    waitingCount: Math.max(0, snapshot.sentEntries.length - failure.item_position - 1),
    message: partialImportMessage(report),
    firstNoteId: report.first_note_id,
    importBatchId: reviewableBatchId(report),
  };
  if (report.imported.length === 0) {
    return { recovery: stopped, remainingItems: null, commitLockReason: null, savedNoteIds: [], savedUnderSourceId: null };
  }
  try {
    const savedEntries = savedCommitEntriesFor(report.imported_item_positions, snapshot.sentEntries);
    return {
      recovery: stopped,
      remainingItems: remainingItemsAfterPartialCommit(
        snapshot.selection, snapshot.sentEntries, savedEntries, REMAINDER_KEY_GENERATION_PLACEHOLDER,
      ),
      commitLockReason: null,
      savedNoteIds: report.imported,
      savedUnderSourceId: savedUnderSourceIdOf(report),
    };
  } catch (error) {
    return {
      recovery: {
        kind: 'unmatched',
        message: `Imported, but updating the preview failed: ${describeError(error).summary}`,
        firstNoteId: report.first_note_id,
        importBatchId: reviewableBatchId(report),
      },
      remainingItems: null,
      commitLockReason: unmatchedPartialCommitLockReason(report),
      savedNoteIds: report.imported,
      savedUnderSourceId: savedUnderSourceIdOf(report),
    };
  }
}
