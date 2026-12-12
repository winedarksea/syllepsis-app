// A settings section's draft + dirty + save lifecycle, and the aggregate "any section unsaved"
// flag SettingsView reports to its host (the launch screen guards its close on it).

import { createContext, useCallback, useContext, useEffect, useId, useMemo, useState } from 'react';

/** Receives each mounted section draft's dirty state, keyed by a per-draft id. */
type ReportSectionDraftDirty = (draftId: string, dirty: boolean) => void;

export const SettingsDirtyReportContext = createContext<ReportSectionDraftDirty | null>(null);

/**
 * Collects section drafts' dirty flags under SettingsDirtyReportContext and calls
 * `onDirtyChange` whenever "any draft unsaved" flips. Returns the reporter to provide.
 */
export function useAggregateSettingsDirty(onDirtyChange?: (dirty: boolean) => void): ReportSectionDraftDirty {
  const [dirtyDraftIds, setDirtyDraftIds] = useState<ReadonlySet<string>>(() => new Set());
  const reportSectionDraftDirty = useCallback((draftId: string, dirty: boolean) => {
    setDirtyDraftIds((previous) => {
      if (previous.has(draftId) === dirty) return previous;
      const next = new Set(previous);
      if (dirty) next.add(draftId); else next.delete(draftId);
      return next;
    });
  }, []);
  const anyDraftDirty = dirtyDraftIds.size > 0;
  useEffect(() => { onDirtyChange?.(anyDraftDirty); }, [anyDraftDirty, onDirtyChange]);
  return reportSectionDraftDirty;
}

// `onError` receives the raw rejection so a stale-config refusal (`StaleConfigError`) stays typed.
export function useSectionDraft<T>(value: T, save: (draft: T) => Promise<void>, onError: (error: unknown) => void) {
  const [draft, setDraft] = useState<T>(value);
  const [saving, setSaving] = useState(false);
  useEffect(() => { setDraft(value); }, [value]);
  const dirty = useMemo(() => JSON.stringify(draft) !== JSON.stringify(value), [draft, value]);
  const commit = useCallback(async () => {
    setSaving(true);
    try { await save(draft); }
    catch (e) { onError(e); }
    finally { setSaving(false); }
  }, [draft, save, onError]);

  const reportSectionDraftDirty = useContext(SettingsDirtyReportContext);
  const draftId = useId();
  useEffect(() => { reportSectionDraftDirty?.(draftId, dirty); }, [reportSectionDraftDirty, draftId, dirty]);
  // An unmounted section's draft is gone, so it no longer counts as unsaved.
  useEffect(() => () => reportSectionDraftDirty?.(draftId, false), [reportSectionDraftDirty, draftId]);

  return { draft, setDraft, dirty, saving, commit };
}
