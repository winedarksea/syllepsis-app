import { useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { describeError, type DescribedError } from '../../lib/describeError';
import type { ImportBatchSummary } from '../../types';

export interface ImportBatchSummariesState {
  /** Newest first; empty until the first answer and when the book has no imports. */
  batches: ImportBatchSummary[];
  loaded: boolean;
  error: DescribedError | null;
}

const NOT_LOADED: ImportBatchSummariesState = { batches: [], loaded: false, error: null };

/**
 * The book's import batches with review progress, read again whenever `revision` changes (the
 * Notebox passes its note list in This import, so a placement, trash or category change refreshes
 * the counts). A failed read keeps the last batches; the Notebox reports it when it has none to show.
 */
export function useImportBatchSummaries(revision: unknown, enabled = true): ImportBatchSummariesState {
  const [summaries, setSummaries] = useState<ImportBatchSummariesState>(NOT_LOADED);
  const latestRequestIdRef = useRef(0);

  useEffect(() => {
    if (!enabled) return undefined;
    const requestId = latestRequestIdRef.current + 1;
    latestRequestIdRef.current = requestId;
    let cancelled = false;
    api.importBatches()
      .then((batches) => {
        if (!cancelled && requestId === latestRequestIdRef.current) setSummaries({ batches, loaded: true, error: null });
      })
      .catch((error) => {
        if (!cancelled && requestId === latestRequestIdRef.current) {
          setSummaries((current) => ({ ...current, loaded: true, error: describeError(error) }));
        }
      });
    return () => { cancelled = true; };
  }, [revision, enabled]);

  return summaries;
}
