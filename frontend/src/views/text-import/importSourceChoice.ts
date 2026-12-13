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
  pendingRetry: ImportSourceRetryContinuation | null;
}

/**
 * What a part-way commit fixed for its remainder. The retry sends `sourceId` back so the whole
 * document stays one source (the batch id lives once, in ImportDraft.importBatchId), and the
 * source fields stay locked meanwhile: a changed title, kind or toggle would split one document
 * across a source and own notes, or give one source id two titles.
 */
export interface ImportSourceRetryContinuation {
  /** The source the saved notes cite; null when they were imported as the writer's own notes. */
  sourceId: string | null;
}

/** What one commit outcome means for the source choice (see sourceChoiceAfterCommit). */
export interface ImportSourceCommitResult {
  savedAnyNote: boolean;
  /** The source the saved notes cite, from the commit report; null when none was saved as one. */
  savedUnderSourceId: string | null;
  remainderWaitsForRetry: boolean;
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
 * Fills title, kind and file name from a picked file (`picked` is a path, content:// URI or file
 * name). While a remainder waits nothing changes: the remainder still belongs to the document
 * already partly saved, so its retry must join that source. The next preview (a new import)
 * prefills from the newly picked file.
 */
export function sourceChoiceForPickedFile(choice: ImportSourceChoice, picked: string): ImportSourceChoice {
  if (choice.pendingRetry) return choice;
  const fileName = pickedFileDisplayName(picked);
  const titleFromFile = fileName.replace(FILE_EXTENSION, '').trim() || fileName;
  const titleIsStillPrefilled = choice.title.trim() === '' || choice.title === choice.prefilledTitle;
  return {
    ...choice,
    title: titleIsStillPrefilled ? titleFromFile : choice.title,
    prefilledTitle: titleFromFile,
    kind: sourceKindForFileName(fileName),
    originalFilename: fileName,
  };
}

/** Why Import must wait, or null. A source with no title would be refused by core anyway. */
export function sourceChoiceCommitBlockReason(choice: ImportSourceChoice): string | null {
  return choice.importAsSource && !choice.title.trim() ? MISSING_SOURCE_TITLE_REASON : null;
}

/** The commit request's source fields; empty for the writer's own notes. The batch fields come
 * from importBatchOriginFor, so a request carries each retry id from exactly one place. */
export function importSourceOriginFields(
  choice: ImportSourceChoice,
): Pick<TextImportOriginRequest, 'import_as_source' | 'source'> {
  if (!choice.importAsSource) return {};
  const retrySourceId = choice.pendingRetry?.sourceId;
  return {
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
 * Keeps the source a part-way commit used while its remainder waits. A commit that saved nothing
 * leaves any earlier continuation as it was (a retry that failed before its first note must still
 * join the first attempt's source); one that leaves nothing waiting ends it.
 */
export function sourceChoiceAfterCommit(choice: ImportSourceChoice, result: ImportSourceCommitResult): ImportSourceChoice {
  if (!result.savedAnyNote) return choice;
  const pendingRetry = result.remainderWaitsForRetry
    ? { sourceId: choice.importAsSource ? (choice.pendingRetry?.sourceId ?? result.savedUnderSourceId) : null }
    : null;
  return { ...choice, pendingRetry };
}

/** A fresh preview is a fresh import, so its notes form a new source. */
export function sourceChoiceForNewPreview(choice: ImportSourceChoice): ImportSourceChoice {
  return choice.pendingRetry === null ? choice : { ...choice, pendingRetry: null };
}

/**
 * The choice for a new preview of `sourceFileName` (null for pasted or edited text): a new import,
 * prefilled from the file when it is not the one the choice already describes. A file picked
 * while a remainder waited was left alone then (see sourceChoiceForPickedFile); this catches up.
 */
export function sourceChoiceForNewImport(choice: ImportSourceChoice, sourceFileName: string | null): ImportSourceChoice {
  const newImportChoice = sourceChoiceForNewPreview(choice);
  if (!sourceFileName || sourceFileName === newImportChoice.originalFilename) return newImportChoice;
  return sourceChoiceForPickedFile(newImportChoice, sourceFileName);
}
