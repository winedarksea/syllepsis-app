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
  /** The source id the first commit minted. A retry of the unsaved remainder sends it back, so
   * the whole document stays one source; a new preview starts a new source. */
  sourceId: string | null;
}

export const EMPTY_IMPORT_SOURCE_CHOICE: ImportSourceChoice = {
  importAsSource: false,
  title: '',
  kind: SOURCE_KIND_TEXT,
  originalFilename: null,
  prefilledTitle: '',
  sourceId: null,
};

export const MISSING_SOURCE_TITLE_REASON = 'Give the source a title to import it as a source.';

const FILE_EXTENSION = /\.[^.]+$/;

/** The kind a file's extension implies; anything not a PDF is text by the time it is imported. */
function sourceKindForFileName(fileName: string): string {
  return fileName.toLowerCase().endsWith(`.${SOURCE_KIND_PDF}`) ? SOURCE_KIND_PDF : SOURCE_KIND_TEXT;
}

/** Fills title, kind and file name from a picked file (`picked` is a path or content:// URI). */
export function sourceChoiceForPickedFile(choice: ImportSourceChoice, picked: string): ImportSourceChoice {
  const fileName = pickedFileDisplayName(picked);
  const titleFromFile = fileName.replace(FILE_EXTENSION, '').trim() || fileName;
  const titleIsStillPrefilled = choice.title.trim() === '' || choice.title === choice.prefilledTitle;
  return {
    ...choice,
    title: titleIsStillPrefilled ? titleFromFile : choice.title,
    prefilledTitle: titleFromFile,
    kind: sourceKindForFileName(fileName),
    originalFilename: fileName,
    sourceId: null,
  };
}

/** Why Import must wait, or null. A source with no title would be refused by core anyway. */
export function sourceChoiceCommitBlockReason(choice: ImportSourceChoice): string | null {
  return choice.importAsSource && !choice.title.trim() ? MISSING_SOURCE_TITLE_REASON : null;
}

/** The commit request's provenance; undefined keeps core's default (the writer's own notes). */
export function importOriginRequestFor(choice: ImportSourceChoice): TextImportOriginRequest | undefined {
  if (!choice.importAsSource) return undefined;
  return {
    import_as_source: true,
    source: {
      ...(choice.sourceId ? { source_id: choice.sourceId } : {}),
      title: choice.title.trim(),
      kind: choice.kind,
      ...(choice.originalFilename ? { original_filename: choice.originalFilename } : {}),
    },
  };
}

/** Keeps the id a commit minted, so a retry files the remainder under the same source. */
export function sourceChoiceAfterCommit(choice: ImportSourceChoice, committedSourceId: string | null): ImportSourceChoice {
  if (!choice.importAsSource || !committedSourceId || choice.sourceId === committedSourceId) return choice;
  return { ...choice, sourceId: committedSourceId };
}

/** A fresh preview is a fresh import, so its notes form a new source. */
export function sourceChoiceForNewPreview(choice: ImportSourceChoice): ImportSourceChoice {
  return choice.sourceId === null ? choice : { ...choice, sourceId: null };
}
