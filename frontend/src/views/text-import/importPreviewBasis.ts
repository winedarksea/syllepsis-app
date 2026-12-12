// Which inputs produced the current preview, so the view can tell when the source text or split
// options moved on without it (a stale preview must not be imported silently).

import type { TextImportOptions } from '../../types';
import { TEXT_SOURCE } from './ImportControls';

export interface ImportPreviewBasis {
  source: string;
  /** Null for plugin sources: their text comes from a picked file, not the text box. */
  sourceText: string | null;
  optionsSignature: string;
}

export function previewBasisFor(source: string, sourceText: string, options: TextImportOptions): ImportPreviewBasis {
  return {
    source,
    sourceText: source === TEXT_SOURCE ? sourceText : null,
    optionsSignature: JSON.stringify(options),
  };
}

/** True when the inputs now differ from those that produced (or were accepted for) the preview. */
export function previewInputsChanged(basis: ImportPreviewBasis | null, current: ImportPreviewBasis): boolean {
  if (!basis) return false;
  return basis.source !== current.source
    || basis.sourceText !== current.sourceText
    || basis.optionsSignature !== current.optionsSignature;
}

/** The one action styled as primary, so the next step is never ambiguous. `none` means the
 * recovery panel's own button (Retry, Review imported notes) is the primary one. */
export type ImportPrimaryAction = 'preview' | 'commit' | 'none';

export function importPrimaryAction({ hasPreview, previewIsStale, commitLocked, recoveryOffersAction }: {
  hasPreview: boolean;
  previewIsStale: boolean;
  commitLocked: boolean;
  recoveryOffersAction: boolean;
}): ImportPrimaryAction {
  if (recoveryOffersAction) return 'none';
  if (hasPreview && !previewIsStale && !commitLocked) return 'commit';
  return 'preview';
}
