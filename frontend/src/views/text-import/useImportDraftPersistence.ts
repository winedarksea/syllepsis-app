import { useEffect } from 'react';
import type { ImportCommitEntry, ImportCommitSelection } from './assembleImportCommitItems';
import type { ImportCommitOutcome } from './commitOutcome';
import { draftForStash, stashImportDraft, takeImportDraft, type ImportDraft } from './importDraftStash';

/** What the unmount stash reads; the view refreshes it after every render. */
export interface LatestImportViewState {
  draft: ImportDraft;
  selection: ImportCommitSelection;
  commitEntries: ImportCommitEntry[];
  /** Items changed after the AI split ran, so its proposals no longer match them. */
  llmChunksAreStale: boolean;
  /** A commit still running, whose outcome the restored view must apply. */
  pendingCommitOutcome: Promise<ImportCommitOutcome> | null;
}

interface UseImportDraftPersistenceOptions {
  bookPath: string | null;
  /** Read at unmount, so it must return the latest state, not the first render's. */
  readLatestState: () => LatestImportViewState;
  /** Must also update what `readLatestState` returns synchronously: a StrictMode re-run unmounts at once. */
  restoreDraft: (draft: ImportDraft) => void;
  resumePendingCommit: (pendingOutcome: Promise<ImportCommitOutcome>) => void;
}

/** Restores this book's stashed Import draft on mount and stashes the current one on unmount. */
export function useImportDraftPersistence({
  bookPath, readLatestState, restoreDraft, resumePendingCommit,
}: UseImportDraftPersistenceOptions) {
  useEffect(() => {
    if (!bookPath) return undefined;
    const stashed = takeImportDraft(bookPath);
    if (stashed) {
      restoreDraft(stashed.draft);
      if (stashed.pendingCommitOutcome) resumePendingCommit(stashed.pendingCommitOutcome);
    }
    return () => {
      const { draft, selection, commitEntries, llmChunksAreStale, pendingCommitOutcome } = readLatestState();
      const keptDraft = draftForStash(draft, selection, commitEntries, llmChunksAreStale);
      if (keptDraft || pendingCommitOutcome) {
        stashImportDraft(bookPath, { draft: keptDraft ?? draft, pendingCommitOutcome });
      }
    };
    // Runs once per mount: the callbacks only read refs and setters.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bookPath]);
}
