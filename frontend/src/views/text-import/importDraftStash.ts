// Leaving Import through the sidebar, a shortcut or a book switch unmounts the view without
// asking: views change from too many places to guard each one. The view stashes its whole draft
// here as it unmounts and restores it on return. Keyed by book so a draft never reappears, and
// gets imported, in a different book. Memory only (never localStorage) so source text is not left
// unencrypted outside the book; like other in-progress UI state it does not survive a restart.

import type { TextImportOptions, TextImportPreview } from '../../types';
import { chunkTakesAiProposals, type ImportCommitEntry, type ImportCommitSelection } from './assembleImportCommitItems';
import { outcomeSavedAnyNote, type ImportCommitOutcome, type ImportRecoveryState } from './commitOutcome';
import { TEXT_SOURCE, type PlacementMode } from './ImportControls';
import type { ImportPreviewBasis } from './importPreviewBasis';
import { remainingItemsAfterPartialCommit } from './partialCommitRemainder';
import { withFreshPreviewItemKeys, type EditableImportItem } from './previewItemKeys';
import { DEFAULT_OPTIONS } from './textImportDefaults';
import {
  EMPTY_IMPORT_SOURCE_CHOICE, sourceChoiceAfterCommit, sourceChoiceForNewPreview, type ImportSourceChoice,
} from './importSourceChoice';

/** Everything on the Import page that the user chose or edited. */
export interface ImportDraft {
  sourceText: string;
  options: TextImportOptions;
  source: string;
  placementMode: PlacementMode;
  placementCategory: string;
  placementNoteId: string;
  /** "Keep all as reference" (see importKeepAsReference); it counts only without a placement. */
  keepAsReference: boolean;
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
  /** True once an Import of this preview saved a note: that note took the file's status and
   * aliases, so a retry must not hand them to another note (see frontmatterForCommitAttempt). */
  fileLevelFrontmatterAlreadySaved: boolean;
  /** The picked file the source came from (text file or plugin), named on the import batch.
   * Cleared by any edit in the text box: the text is no longer the file's, so it is Pasted text. */
  sourceFileName: string | null;
  /** The import batch an earlier attempt of this preview saved notes under: a retry files the
   * remainder under it too, so the whole import is reviewed as one. Null until a note is saved. */
  importBatchId: string | null;
  /** The label the latest attempt sent, recorded as it starts; it counts only with `importBatchId`. */
  importBatchLabel: string | null;
  /** Notes this preview's attempts saved, so a duplicate hint can say "In this import". */
  savedNoteIds: string[];
  /** "Import as source", the source's title and kind, and the source id a retry reuses. */
  sourceChoice: ImportSourceChoice;
}

export function emptyImportDraft(): ImportDraft {
  return {
    sourceText: '',
    options: DEFAULT_OPTIONS,
    source: TEXT_SOURCE,
    placementMode: 'unsorted',
    placementCategory: '',
    placementNoteId: '',
    keepAsReference: false,
    preview: null,
    items: [],
    previewGeneration: 0,
    previewHasEdits: false,
    commitLockReason: null,
    recovery: null,
    previewBasis: null,
    fileLevelFrontmatterAlreadySaved: false,
    sourceFileName: null,
    importBatchId: null,
    importBatchLabel: null,
    savedNoteIds: [],
    sourceChoice: EMPTY_IMPORT_SOURCE_CHOICE,
  };
}

/** Draft fields that belong to one preview's imports, reset for a new one: a new preview starts
 * a new import, with a new batch and (when imported as a source) a new source. */
export function draftFieldsForNewImport(
  draft: ImportDraft,
): Pick<ImportDraft, 'importBatchId' | 'importBatchLabel' | 'savedNoteIds' | 'sourceChoice'> {
  return {
    importBatchId: null, importBatchLabel: null, savedNoteIds: [],
    sourceChoice: sourceChoiceForNewPreview(draft.sourceChoice),
  };
}

export function draftWithCommitOutcome(draft: ImportDraft, outcome: ImportCommitOutcome): ImportDraft {
  const next: ImportDraft = {
    ...draft,
    recovery: outcome.recovery,
    commitLockReason: outcome.commitLockReason,
    fileLevelFrontmatterAlreadySaved: draft.fileLevelFrontmatterAlreadySaved || outcomeSavedAnyNote(outcome),
    importBatchId: ('importBatchId' in outcome.recovery ? outcome.recovery.importBatchId : null) ?? draft.importBatchId,
    savedNoteIds: [...draft.savedNoteIds, ...outcome.savedNoteIds],
    sourceChoice: sourceChoiceAfterCommit(draft.sourceChoice, {
      savedAnyNote: outcomeSavedAnyNote(outcome),
      savedUnderSourceId: outcome.savedUnderSourceId,
      remainderWaitsForRetry: outcome.remainingItems !== null,
    }),
  };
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

/** True when the user changed anything from a fresh page, including only options or placement. */
function draftDiffersFromEmpty(draft: ImportDraft): boolean {
  const empty = emptyImportDraft();
  return draft.sourceText.trim() !== ''
    || draft.preview !== null
    || draft.recovery !== null
    || draft.source !== empty.source
    || draft.placementMode !== empty.placementMode
    || draft.placementCategory !== empty.placementCategory
    || draft.placementNoteId !== empty.placementNoteId
    || draft.sourceChoice.importAsSource
    || draft.keepAsReference
    || JSON.stringify(draft.options) !== JSON.stringify(empty.options);
}

/**
 * The draft as it should be kept, or null when there is nothing worth restoring. AI split state
 * (chunks, jobs) lives in the view and is not kept, so a chunk whose AI side was chosen is folded
 * into plain items now: its checked proposals replace its originals, exactly as Import would send.
 *
 * When the chunks are stale (items were edited after the AI ran) nothing is folded: the proposals
 * describe the old text, and folding them would silently replace the user's later edits. The live
 * view blocks Import in that state for the same reason; here the edited items are kept as they are.
 */
export function draftForStash(
  draft: ImportDraft,
  selection: ImportCommitSelection,
  commitEntries: ImportCommitEntry[],
  llmChunksAreStale: boolean,
): ImportDraft | null {
  if (!draftDiffersFromEmpty(draft)) return null;
  if (llmChunksAreStale) return draft;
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
