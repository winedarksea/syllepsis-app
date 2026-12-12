// Leaving Import through the sidebar, a shortcut or a book switch unmounts the view without
// asking: views change from too many places to guard each one. The view stashes its whole draft
// here as it unmounts and restores it on return. Keyed by book so a draft never reappears, and
// gets imported, in a different book. Memory only (never localStorage) so source text is not left
// unencrypted outside the book; like other in-progress UI state it does not survive a restart.

import type { TextImportOptions, TextImportPreview } from '../../types';
import { chunkTakesAiProposals, type ImportCommitEntry, type ImportCommitSelection } from './assembleImportCommitItems';
import type { ImportCommitOutcome, ImportRecoveryState } from './commitOutcome';
import { TEXT_SOURCE, type PlacementMode } from './ImportControls';
import type { ImportPreviewBasis } from './importPreviewBasis';
import { remainingItemsAfterPartialCommit } from './partialCommitRemainder';
import { withFreshPreviewItemKeys, type EditableImportItem } from './previewItemKeys';
import { DEFAULT_OPTIONS } from './textImportDefaults';

/** Everything on the Import page that the user chose or edited. */
export interface ImportDraft {
  sourceText: string;
  options: TextImportOptions;
  source: string;
  placementMode: PlacementMode;
  placementCategory: string;
  placementNoteId: string;
  preview: TextImportPreview | null;
  items: EditableImportItem[];
  /** Bumped per applied preview; keys items and remounts per-preview panels. */
  previewGeneration: number;
  previewHasEdits: boolean;
  /** Set after a fully successful commit, or a part-way one whose saved notes cannot be traced
   * back to the preview: re-committing would then duplicate notes. */
  commitLockReason: string | null;
  /** The last commit's outcome, shown by the recovery panel until the next preview. */
  recovery: ImportRecoveryState | null;
  /** Inputs that produced the preview, or that the user chose to keep it for. */
  previewBasis: ImportPreviewBasis | null;
}

export function emptyImportDraft(): ImportDraft {
  return {
    sourceText: '',
    options: DEFAULT_OPTIONS,
    source: TEXT_SOURCE,
    placementMode: 'unsorted',
    placementCategory: '',
    placementNoteId: '',
    preview: null,
    items: [],
    previewGeneration: 0,
    previewHasEdits: false,
    commitLockReason: null,
    recovery: null,
    previewBasis: null,
  };
}

export function draftWithCommitOutcome(draft: ImportDraft, outcome: ImportCommitOutcome): ImportDraft {
  const next: ImportDraft = { ...draft, recovery: outcome.recovery, commitLockReason: outcome.commitLockReason };
  if (outcome.remainingItems) {
    const nextGeneration = draft.previewGeneration + 1;
    next.items = withFreshPreviewItemKeys(outcome.remainingItems, nextGeneration);
    next.previewGeneration = nextGeneration;
    // The remainder cannot be reproduced by re-running the preview, so it counts as edited.
    next.previewHasEdits = true;
  } else if (outcome.recovery.kind === 'imported') {
    next.previewHasEdits = false;
  }
  return next;
}

/**
 * The draft as it should be kept, or null when there is nothing worth restoring. AI split state
 * (chunks, jobs) lives in the view and is not kept, so a chunk whose AI side was chosen is folded
 * into plain items now: its checked proposals replace its originals, exactly as Import would send.
 */
export function draftForStash(
  draft: ImportDraft,
  selection: ImportCommitSelection,
  commitEntries: ImportCommitEntry[],
): ImportDraft | null {
  const worthKeeping = draft.sourceText.trim() !== '' || draft.preview !== null || draft.recovery !== null;
  if (!worthKeeping) return null;
  const anyChunkTakesAiProposals = [...selection.chunkByPosition.values()]
    .some((chunk) => chunkTakesAiProposals(chunk, selection.chunkSides, selection.llmJobs));
  if (!anyChunkTakesAiProposals) return draft;
  const nextGeneration = draft.previewGeneration + 1;
  return {
    ...draft,
    items: remainingItemsAfterPartialCommit(selection, commitEntries, [], nextGeneration),
    previewGeneration: nextGeneration,
    previewHasEdits: true,
  };
}

export interface StashedImportDraft {
  draft: ImportDraft;
  /** A commit still running when the view closed; its outcome is applied on return. */
  pendingCommitOutcome: Promise<ImportCommitOutcome> | null;
}

const stashedDraftsByBookPath = new Map<string, StashedImportDraft>();

export function stashImportDraft(bookPath: string, stashed: StashedImportDraft) {
  stashedDraftsByBookPath.set(bookPath, stashed);
}

/** Hands the stashed draft for this book to the caller, at most once. */
export function takeImportDraft(bookPath: string): StashedImportDraft | null {
  const stashed = stashedDraftsByBookPath.get(bookPath) ?? null;
  stashedDraftsByBookPath.delete(bookPath);
  return stashed;
}
