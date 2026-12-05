import type { ImportLlmJobResult, TextImportLlmChunk, TextImportPreviewItem } from '../../types';
import type { ChunkSide } from './LlmImportPanel';
import { toBackendImportItem, type EditableImportItem } from './previewItemKeys';

export interface ImportCommitSelection {
  items: EditableImportItem[];
  chunkByPosition: Map<number, TextImportLlmChunk>;
  chunkSides: Record<number, ChunkSide>;
  llmJobs: Record<number, ImportLlmJobResult>;
  proposalChecks: Record<number, boolean[]>;
}

/**
 * Builds the commit payload: per chunk, either the accepted deterministic items or the checked AI
 * proposals (only when the AI side is selected and its job completed with proposals).
 */
export function assembleImportCommitItems({
  items,
  chunkByPosition,
  chunkSides,
  llmJobs,
  proposalChecks,
}: ImportCommitSelection): TextImportPreviewItem[] {
  const out: TextImportPreviewItem[] = [];
  const consumedChunks = new Set<number>();
  items.forEach((item, position) => {
    const chunk = chunkByPosition.get(position);
    const job = chunk ? llmJobs[chunk.index] : undefined;
    const aiWins =
      chunk !== undefined
      && (chunkSides[chunk.index] ?? 'deterministic') === 'ai'
      && job?.status === 'complete'
      && job.proposed.length > 0;
    if (chunk && aiWins && job) {
      if (consumedChunks.has(chunk.index)) return;
      consumedChunks.add(chunk.index);
      const checks = proposalChecks[chunk.index] ?? job.proposed.map(() => true);
      const firstDeterministic = items[chunk.item_indices[0]];
      const startsCategory = firstDeterministic?.intended_prior?.target === 'category';
      job.proposed.forEach((proposal, proposalIndex) => {
        if (!checks[proposalIndex]) return;
        const heading = chunk.heading ?? null;
        out.push({
          index: 0,
          title: proposal.title || 'Imported note',
          body: proposal.body,
          block_kind: 'paragraph',
          category_context: heading,
          intended_prior:
            heading && startsCategory && !out.some((existing) => existing.category_context === heading)
              ? { target: 'category', target_label: heading, kind: 'new_paragraph' }
              : { target: 'previous_imported_note', target_label: null, kind: 'new_paragraph' },
          warnings: [],
          categories: proposal.categories.filter((category) => category !== heading),
          parent_index: null,
          depth: 0,
        });
      });
      return;
    }
    if (item.accepted) out.push(toBackendImportItem(item));
  });
  return out.map((item, index) => ({ ...item, index }));
}
