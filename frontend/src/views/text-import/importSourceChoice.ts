// "Import as source": the Import page's choice to file the notes as someone else's material (a
// paper, a PDF) rather than the writer's own, with the source's title and kind. Core stamps
// `metadata.origin.source` on every note (app/text_import/commit_origin.rs), each with its own
// page range from the preview item.

import { pickedFileDisplayName } from '../../lib/pickedFileDisplayName';
import { SOURCE_KIND_PDF, SOURCE_KIND_TEXT } from '../../lib/noteSource';
import type { TextImportOriginRequest } from '../../types';

export interface ImportSourceChoice {
  importAsSource: boolean;
  title: string;
  /** A key of SOURCE_KIND_LABELS, or any short label. */
  kind: string;
  originalFilename: string | null;
  /** The title last filled in from a picked file. A new pick replaces the title only while it
   * still equals this, so a title the writer typed is never overwritten. */
  prefilledTitle: string;
  /** Set while a part-way commit's unsaved remainder waits for a retry; a new preview clears it. */
  pendingRetry: ImportRetryContinuation | null;
}

/**
 * The ids a part-way commit filed its saved notes under. The retry sends them back so the whole
 * document stays one import batch and one source, and the source fields stay locked meanwhile:
 * a changed title or kind would give one source id two titles across its notes.
 */
export interface ImportRetryContinuation {
  importBatchId: string;
  sourceId: string | null;
}

/** The ids a commit report filed its notes under. */
export interface CommittedImportIds {
  importBatchId: string;
  sourceId: string | null;
}

export const EMPTY_IMPORT_SOURCE_CHOICE: ImportSourceChoice = {
  importAsSource: false,
  title: '',
  kind: SOURCE_KIND_TEXT,
  originalFilename: null,
  prefilledTitle: '',
  pendingRetry: null,
};

export const MISSING_SOURCE_TITLE_REASON = 'Give the source a title to import it as a source.';

export const SOURCE_CHOICE_LOCKED_FOR_RETRY_REASON =
  'Kept as it was for the notes already saved, so the rest join the same import. Preview again to change it.';

const FILE_EXTENSION = /\.[^.]+$/;

/** The kind a file's extension implies; anything not a PDF is text by the time it is imported. */
function sourceKindForFileName(fileName: string): string {
  return fileName.toLowerCase().endsWith(`.${SOURCE_KIND_PDF}`) ? SOURCE_KIND_PDF : SOURCE_KIND_TEXT;
}

/**
 * Fills title, kind and file name from a picked file (`picked` is a path or content:// URI).
 * Re-picking the same file while a remainder waits keeps everything, so the retry still joins the
 * notes already saved; any other file is a new document and starts a new source.
 */
export function sourceChoiceForPickedFile(choice: ImportSourceChoice, picked: string): ImportSourceChoice {
  const fileName = pickedFileDisplayName(picked);
  if (choice.pendingRetry && fileName === choice.originalFilename) return choice;
  const titleFromFile = fileName.replace(FILE_EXTENSION, '').trim() || fileName;
  const titleIsStillPrefilled = choice.title.trim() === '' || choice.title === choice.prefilledTitle;
  return {
    ...choice,
    title: titleIsStillPrefilled ? titleFromFile : choice.title,
    prefilledTitle: titleFromFile,
    kind: sourceKindForFileName(fileName),
    originalFilename: fileName,
    pendingRetry: null,
  };
}

/** Why Import must wait, or null. A source with no title would be refused by core anyway. */
export function sourceChoiceCommitBlockReason(choice: ImportSourceChoice): string | null {
  return choice.importAsSource && !choice.title.trim() ? MISSING_SOURCE_TITLE_REASON : null;
}

/** The commit request's provenance; undefined keeps core's default (a new batch of own notes). */
export function importOriginRequestFor(choice: ImportSourceChoice): TextImportOriginRequest | undefined {
  const retryBatch = choice.pendingRetry ? { import_batch_id: choice.pendingRetry.importBatchId } : {};
  if (!choice.importAsSource) return choice.pendingRetry ? retryBatch : undefined;
  const retrySourceId = choice.pendingRetry?.sourceId;
  return {
    ...retryBatch,
    import_as_source: true,
    source: {
      ...(retrySourceId ? { source_id: retrySourceId } : {}),
      title: choice.title.trim(),
      kind: choice.kind,
      ...(choice.originalFilename ? { original_filename: choice.originalFilename } : {}),
    },
  };
}

/**
 * Keeps the ids a part-way commit used while its remainder waits. A commit that wrote nothing
 * (`committedIds` null) leaves any earlier continuation as it was; a complete one ends it.
 */
export function sourceChoiceAfterCommit(
  choice: ImportSourceChoice,
  committedIds: CommittedImportIds | null,
  remainderWaitsForRetry: boolean,
): ImportSourceChoice {
  if (!committedIds) return choice;
  const pendingRetry = remainderWaitsForRetry
    ? { importBatchId: committedIds.importBatchId, sourceId: choice.importAsSource ? committedIds.sourceId : null }
    : null;
  return { ...choice, pendingRetry };
}

/** A fresh preview is a fresh import, so its notes form a new batch and a new source. */
export function sourceChoiceForNewPreview(choice: ImportSourceChoice): ImportSourceChoice {
  return choice.pendingRetry === null ? choice : { ...choice, pendingRetry: null };
}
