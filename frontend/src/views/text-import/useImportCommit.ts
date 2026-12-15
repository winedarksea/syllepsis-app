import { useCallback, useEffect, useRef } from 'react';
import { api } from '../../lib/api';
import { describeError } from '../../lib/describeError';
import { useStore } from '../../lib/store';
import type { TextImportCommitRequest, TextImportOriginRequest, TextImportPlacement, TextImportPreview } from '../../types';
import {
  frontmatterForCommitAttempt,
  outcomeForCommitReport,
  outcomeForRejectedCommit,
  type ImportCommitOutcome,
  type ImportCommitSnapshot,
} from './commitOutcome';
import { draftWithCommitOutcome, type ImportDraft } from './importDraftStash';

interface UseImportCommitOptions {
  preview: TextImportPreview | null;
  /** The selection and payload as they are now; a commit resolves against this snapshot. */
  snapshot: ImportCommitSnapshot;
  placement: TextImportPlacement;
  /** The import batch to file the notes under, and the source when imported as one
   * (see importCommitOriginFor). */
  origin: TextImportOriginRequest;
  /** Every note stays outside the manuscript (see importKeepsNotesAsReference). */
  keepReferenceField: Pick<TextImportCommitRequest, 'keep_as_reference'>;
  /** An earlier attempt on this preview already saved a note (and with it the file's status). */
  fileLevelFrontmatterAlreadySaved: boolean;
  commitDisabled: boolean;
  updateDraft: (update: (draft: ImportDraft) => ImportDraft) => void;
  setBusy: (busy: boolean) => void;
  setError: (message: string | null) => void;
  /** Called when the preview is replaced by a remainder: chunk positions no longer apply. */
  resetLlmState: () => void;
}

/**
 * Runs Import and applies its outcome to the draft. The view never navigates away afterwards:
 * the recovery panel reports what was saved, and "Review imported notes" is the user's choice.
 *
 * A commit can outlive the view (the user switches views while it runs). Its outcome is then not
 * applied here; `pendingCommitOutcomeRef` goes into the draft stash and the restored view applies
 * it via `resumePendingCommit`, so a retry can never resend notes that were already saved.
 */
export function useImportCommit({
  preview, snapshot, placement, origin, keepReferenceField, fileLevelFrontmatterAlreadySaved, commitDisabled, updateDraft, setBusy, setError, resetLlmState,
}: UseImportCommitOptions) {
  const setCategories = useStore((s) => s.setCategories);
  const setUnsortedCount = useStore((s) => s.setUnsortedCount);
  const mountedRef = useRef(true);
  const pendingCommitOutcomeRef = useRef<Promise<ImportCommitOutcome> | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);

  const applyCommitOutcome = useCallback((outcome: ImportCommitOutcome) => {
    updateDraft((draft) => draftWithCommitOutcome(draft, outcome));
    if (outcome.remainingItems) resetLlmState();
  }, [resetLlmState, updateDraft]);

  /** Store-level, so it runs even when the view closed during the commit. */
  const refreshSidebarAfterCommit = useCallback(async (): Promise<string | null> => {
    try {
      const [freshCategories, freshUnsorted] = await Promise.all([api.allCategories(), api.unsortedNotes()]);
      setCategories(freshCategories);
      setUnsortedCount(freshUnsorted.length);
      return null;
    } catch (error) {
      return `Imported, but refreshing the sidebar failed: ${describeError(error).summary}`;
    }
  }, [setCategories, setUnsortedCount]);

  const commitImport = useCallback(async () => {
    if (!preview || commitDisabled) return;
    setBusy(true);
    setError(null);
    // Before the source text can change under the running commit.
    updateDraft((draft) => ({ ...draft, importBatchLabel: origin.import_batch_label ?? null }));
    const commitSnapshot = snapshot;
    const outcomePromise = api
      .commitTextImport({
        items: commitSnapshot.sentEntries.map((entry) => entry.item),
        categories: preview.categories,
        placement,
        frontmatter: frontmatterForCommitAttempt(preview.frontmatter ?? null, fileLevelFrontmatterAlreadySaved),
        origin,
        ...keepReferenceField,
      })
      .then(
        (report) => outcomeForCommitReport(report, commitSnapshot),
        // An Err means nothing was written, so the preview stays editable and retrying is safe.
        (error) => outcomeForRejectedCommit(error),
      );
    pendingCommitOutcomeRef.current = outcomePromise;
    const outcome = await outcomePromise;
    // Applied in the same task as the mount check, so the outcome lands exactly once: here, or
    // in the view restored from the stash that captured the pending promise.
    if (!mountedRef.current) {
      if (outcome.recovery.kind !== 'not_saved') await refreshSidebarAfterCommit();
      return;
    }
    applyCommitOutcome(outcome);
    pendingCommitOutcomeRef.current = null;
    const refreshError = outcome.recovery.kind === 'not_saved' ? null : await refreshSidebarAfterCommit();
    if (!mountedRef.current) return;
    setError(refreshError);
    setBusy(false);
  }, [
    applyCommitOutcome, commitDisabled, fileLevelFrontmatterAlreadySaved, keepReferenceField, origin, placement, preview,
    refreshSidebarAfterCommit, setBusy, setError, snapshot, updateDraft,
  ]);

  const resumePendingCommit = useCallback(async (pendingOutcome: Promise<ImportCommitOutcome>) => {
    setBusy(true);
    pendingCommitOutcomeRef.current = pendingOutcome;
    const outcome = await pendingOutcome;
    if (!mountedRef.current) return;
    applyCommitOutcome(outcome);
    pendingCommitOutcomeRef.current = null;
    setBusy(false);
  }, [applyCommitOutcome, setBusy]);

  return { commitImport, resumePendingCommit, pendingCommitOutcomeRef };
}
