import type { TextImportPreviewItem } from '../../types';
import {
  chunkTakesAiProposals,
  type ImportCommitEntry,
  type ImportCommitSelection,
} from './assembleImportCommitItems';
import { toBackendImportItem, type EditableImportItem } from './previewItemKeys';

function aiProposalKey(chunkIndex: number, proposalIndex: number): string {
  return `${chunkIndex}:${proposalIndex}`;
}

/**
 * The preview to keep after a commit saved some notes and then stopped: exactly the unsaved part
 * of the user's choices, as plain editable items, so Import can be retried without a re-run.
 *
 * - Saved notes (editable or AI proposal) are dropped, so a retry cannot save them twice.
 * - A chunk whose AI side was chosen is replaced by its unsaved checked proposals. Its
 *   deterministic originals stay out: bringing them back would save that text a second time
 *   next to the proposals already on disk. Unchecked proposals were declined and are dropped.
 * - Every other item keeps its accepted flag, including items the user switched off.
 *
 * The result is a new preview (the AI split must start over because positions changed), so
 * items get fresh keys under `nextPreviewGeneration` and `index` equal to their position.
 */
export function remainingItemsAfterPartialCommit(
  selection: ImportCommitSelection,
  sentEntries: ImportCommitEntry[],
  savedEntries: ImportCommitEntry[],
  nextPreviewGeneration: number,
): EditableImportItem[] {
  const savedItemKeys = new Set<string>();
  const savedProposalKeys = new Set<string>();
  savedEntries.forEach(({ source }) => {
    if (source.kind === 'editable_item') savedItemKeys.add(source.preview_item_key);
    else savedProposalKeys.add(aiProposalKey(source.chunk_index, source.proposal_index));
  });

  const unsavedProposalsByChunk = new Map<number, TextImportPreviewItem[]>();
  sentEntries.forEach(({ item, source }) => {
    if (source.kind !== 'ai_proposal') return;
    if (savedProposalKeys.has(aiProposalKey(source.chunk_index, source.proposal_index))) return;
    const chunkProposals = unsavedProposalsByChunk.get(source.chunk_index) ?? [];
    chunkProposals.push(item);
    unsavedProposalsByChunk.set(source.chunk_index, chunkProposals);
  });

  const remaining: { item: TextImportPreviewItem; accepted: boolean }[] = [];
  const consumedAiChunks = new Set<number>();
  selection.items.forEach((item, position) => {
    const chunk = selection.chunkByPosition.get(position);
    if (chunk && chunkTakesAiProposals(chunk, selection.chunkSides, selection.llmJobs)) {
      if (consumedAiChunks.has(chunk.index)) return;
      consumedAiChunks.add(chunk.index);
      unsavedProposalsByChunk.get(chunk.index)?.forEach((proposal) => {
        remaining.push({ item: proposal, accepted: true });
      });
      return;
    }
    if (savedItemKeys.has(item.preview_item_key)) return;
    remaining.push({ item: toBackendImportItem(item), accepted: item.accepted });
  });

  return remaining.map(({ item, accepted }, position) => ({
    ...item,
    index: position,
    accepted,
    preview_item_key: `${nextPreviewGeneration}:${position}`,
  }));
}
