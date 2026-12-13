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

/** Which place owns the one button styled as primary, so the next step is never ambiguous:
 * the controls' Preview or Import, the recovery panel's Retry / Review, or the stale-preview
 * notice's Refresh. Every other button renders plain, even when it is disabled. */
export type ImportPrimaryAction = 'preview' | 'commit' | 'recovery' | 'stale_notice';

export function importPrimaryAction({ hasPreview, previewIsStale, commitLocked, recoveryOffersAction }: {
  hasPreview: boolean;
  previewIsStale: boolean;
  commitLocked: boolean;
  recoveryOffersAction: boolean;
}): ImportPrimaryAction {
  // The stale notice is the only way forward while it shows: Import and Retry are paused.
  if (hasPreview && previewIsStale) return 'stale_notice';
  if (recoveryOffersAction) return 'recovery';
  if (hasPreview && !commitLocked) return 'commit';
  return 'preview';
}
