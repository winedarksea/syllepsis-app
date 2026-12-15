// The import batch a commit files its notes under. The first commit of a preview starts a batch
// (core mints the id); a retry of the unsaved remainder passes that id back, so an import that
// failed part-way is still one import in Notebox ▸ This import.

import type { TextImportOriginRequest } from '../../types';
import type { ImportDraft } from './importDraftStash';
import { importSourceOriginFields } from './importSourceChoice';

/** The batch label when the text was pasted rather than read from a picked file. */
export const PASTED_TEXT_IMPORT_LABEL = 'Pasted text';

export function importBatchOriginFor(
  draft: Pick<ImportDraft, 'importBatchId' | 'importBatchLabel' | 'sourceFileName'>,
): TextImportOriginRequest {
  const labelForNewBatch = draft.sourceFileName ?? PASTED_TEXT_IMPORT_LABEL;
  return {
    ...(draft.importBatchId ? { import_batch_id: draft.importBatchId } : {}),
    // A batch keeps its label: the source text may be edited while its remainder waits.
    import_batch_label: (draft.importBatchId ? draft.importBatchLabel : null) ?? labelForNewBatch,
  };
}

/** The whole commit origin: always the batch (id on a retry, label every time), plus the source
 * fields when "Import as source" is on. */
export function importCommitOriginFor(
  draft: Pick<ImportDraft, 'importBatchId' | 'importBatchLabel' | 'sourceFileName' | 'sourceChoice'>,
): TextImportOriginRequest {
  return { ...importBatchOriginFor(draft), ...importSourceOriginFields(draft.sourceChoice) };
}
