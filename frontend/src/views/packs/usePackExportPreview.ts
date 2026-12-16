// What the chosen export would hold, counted by the exporter's own rules in core. Asked again after
// every choice; the last answer stays on screen meanwhile, marked as out of date.

import { useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { awaitAllPendingBookWrites } from '../../lib/pendingBookWrites';
import { describeError } from '../../lib/describeError';
import type { ExportPreview, ExportSpec } from '../../types';

interface PackExportPreviewState {
  /** The latest counts, possibly for an earlier choice: see `current`. */
  preview: ExportPreview | null;
  /** The counts are for the choices on screen. */
  current: boolean;
  error: string | null;
}

/** `scope` null: nothing is chosen yet, so there is nothing to count. `active` false: not on screen. */
export function usePackExportPreview(scope: ExportSpec | null, active: boolean): PackExportPreviewState {
  const [answer, setAnswer] = useState<{ scopeKey: string; preview: ExportPreview | null; error: string | null } | null>(null);
  // The spec is rebuilt on every render; its content is what decides whether to ask again.
  const scopeKey = scope && active ? JSON.stringify(scope) : null;

  useEffect(() => {
    if (scopeKey === null) return;
    let superseded = false;
    void (async () => {
      try {
        // A note left a moment ago may still be saving; count it as it will be exported.
        await awaitAllPendingBookWrites();
        if (superseded) return;
        const preview = await api.previewPackExport(JSON.parse(scopeKey) as ExportSpec);
        if (!superseded) setAnswer({ scopeKey, preview, error: null });
      } catch (error) {
        if (!superseded) setAnswer({ scopeKey, preview: null, error: describeError(error).summary });
      }
    })();
    return () => { superseded = true; };
  }, [scopeKey]);

  if (scope === null || answer === null) return { preview: null, current: false, error: null };
  return { preview: answer.preview, current: answer.scopeKey === scopeKey, error: answer.error };
}
