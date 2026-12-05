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
 * Where a payload item came from. The backend's saved-item report names payload positions, and the
 * view needs this link to drop saved items from the preview (or uncheck saved AI proposals).
 */
export type ImportCommitSource =
  | { kind: 'editable_item'; preview_item_key: string }
  | { kind: 'ai_proposal'; chunk_index: number; proposal_index: number };

export interface ImportCommitEntry {
  item: TextImportPreviewItem;
  source: ImportCommitSource;
}

/**
 * Builds the commit payload: per chunk, either the accepted deterministic items or the checked AI
 * proposals (only when the AI side is selected and its job completed with proposals). Entry N is
 * the payload item at `request.items[N]`.
 */
export function assembleImportCommitItems({
  items,
  chunkByPosition,
  chunkSides,
  llmJobs,
  proposalChecks,
}: ImportCommitSelection): ImportCommitEntry[] {
  const out: ImportCommitEntry[] = [];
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
        const proposalItem: TextImportPreviewItem = {
          index: 0,
          title: proposal.title || 'Imported note',
          body: proposal.body,
          block_kind: 'paragraph',
          category_context: heading,
          intended_prior:
            heading && startsCategory && !out.some((existing) => existing.item.category_context === heading)
              ? { target: 'category', target_label: heading, kind: 'new_paragraph' }
              : { target: 'previous_imported_note', target_label: null, kind: 'new_paragraph' },
          warnings: [],
          categories: proposal.categories.filter((category) => category !== heading),
          parent_index: null,
          depth: 0,
        };
        out.push({
          item: proposalItem,
          source: { kind: 'ai_proposal', chunk_index: chunk.index, proposal_index: proposalIndex },
        });
      });
      return;
    }
    if (item.accepted) {
      out.push({
        item: toBackendImportItem(item),
        source: { kind: 'editable_item', preview_item_key: item.preview_item_key },
      });
    }
  });
  return out.map((entry, index) => ({ ...entry, item: { ...entry.item, index } }));
}

/**
 * Resolves the backend's saved payload positions back to the entries that were sent. A position
 * outside the payload means the report and the request disagree, which must not pass silently.
 */
export function savedCommitEntriesFor(
  savedPositions: number[],
  sentEntries: ImportCommitEntry[],
): ImportCommitEntry[] {
  return savedPositions.map((position) => {
    const entry = sentEntries[position];
    if (!entry) throw new Error(`Import report named payload position ${position}, which was not sent.`);
    return entry;
  });
}
