// The import batch a commit files its notes under. The first commit of a preview starts a batch
// (core mints the id); a retry of the unsaved remainder passes that id back, so an import that
// failed part-way is still one import in Notebox ▸ This import.

import type { TextImportOriginRequest } from '../../types';
import type { ImportDraft } from './importDraftStash';

/** The batch label when the text was pasted rather than read from a picked file. */
export const PASTED_TEXT_IMPORT_LABEL = 'Pasted text';

export function importBatchOriginFor(
  draft: Pick<ImportDraft, 'importBatchId' | 'sourceFileName'>,
): TextImportOriginRequest {
  return {
    ...(draft.importBatchId ? { import_batch_id: draft.importBatchId } : {}),
    import_batch_label: draft.sourceFileName ?? PASTED_TEXT_IMPORT_LABEL,
  };
}
