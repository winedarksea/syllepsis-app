// The opt-in recovery copy of a long paste: the open book's copy, and the calls that keep or drop
// it. Nothing here runs by itself; the writer decides when pasted text goes to disk and when it
// leaves (core-side rules: commands/import_recovery_copy.rs).

import { useCallback, useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import type { ImportRecoveryCopy } from '../../types';

export function useImportRecoveryCopy() {
  const [copy, setCopy] = useState<ImportRecoveryCopy | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    api.readImportRecoveryCopy().then(
      (found) => { if (!disposed) setCopy(found); },
      (readError) => { if (!disposed) setError(describeError(readError).summary); },
    );
    return () => { disposed = true; };
  }, []);

  const run = useCallback(async (work: () => Promise<ImportRecoveryCopy | null>) => {
    setWorking(true);
    setError(null);
    try {
      setCopy(await work());
    } catch (workError) {
      setError(describeError(workError).summary);
    } finally {
      setWorking(false);
    }
  }, []);

  const keepCopy = useCallback((sourceText: string) => run(async () => (
    { saved_at: await api.saveImportRecoveryCopy(sourceText), source_text: sourceText }
  )), [run]);
  const deleteCopy = useCallback(() => run(async () => {
    await api.deleteImportRecoveryCopy();
    return null;
  }), [run]);

  return { copy, working, error, keepCopy, deleteCopy };
}
