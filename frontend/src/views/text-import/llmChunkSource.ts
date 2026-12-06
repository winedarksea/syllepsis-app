// What the AI split chunks: only the accepted (ticked) preview items, as currently edited.
// Unticked items must not reach the model, and edited titles/bodies must replace the text the
// chunks were built from, or the AI side would propose notes from text the user rejected.

import type { TextImportLlmChunk, TextImportPreviewItem } from '../../types';
import { toBackendImportItem, type EditableImportItem } from './previewItemKeys';

export interface LlmChunkSource {
  /** Accepted items, UI fields stripped, in preview order. */
  backendItems: TextImportPreviewItem[];
  /** `fullPositions[i]` is the preview position of `backendItems[i]`. */
  fullPositions: number[];
  /** Changes exactly when the chunk input changes (which items, their text or section). */
  signature: string;
}

export function acceptedLlmChunkSource(items: EditableImportItem[]): LlmChunkSource {
  const backendItems: TextImportPreviewItem[] = [];
  const fullPositions: number[] = [];
  const signatureParts: [number, string, string, string | null][] = [];
  items.forEach((item, position) => {
    if (!item.accepted) return;
    backendItems.push(toBackendImportItem(item));
    fullPositions.push(position);
    // Title, body and section are what the core chunker reads (chunks.rs item_text, heading).
    signatureParts.push([position, item.title, item.body, item.category_context ?? null]);
  });
  return { backendItems, fullPositions, signature: JSON.stringify(signatureParts) };
}

/** Backend chunk `item_indices` are positions in the accepted subset that was sent; the view,
 * commit assembly and panel address items by preview position, so translate them back. */
export function chunksWithPreviewPositions(
  chunks: TextImportLlmChunk[],
  fullPositions: number[],
): TextImportLlmChunk[] {
  return chunks.map((chunk) => ({
    ...chunk,
    item_indices: chunk.item_indices.map((subsetPosition) => {
      const fullPosition = fullPositions[subsetPosition];
      if (fullPosition === undefined) {
        throw new Error(`AI chunk ${chunk.index} names item ${subsetPosition}, which was not sent.`);
      }
      return fullPosition;
    }),
  }));
}

/** Chunk indices whose text and heading are identical before and after a re-chunk: their AI
 * results still describe the same text and are kept; every other chunk's results are dropped. */
export function unchangedChunkIndices(
  previousChunks: TextImportLlmChunk[] | null,
  nextChunks: TextImportLlmChunk[],
): Set<number> {
  const previousByIndex = new Map((previousChunks ?? []).map((chunk) => [chunk.index, chunk]));
  const unchanged = new Set<number>();
  nextChunks.forEach((chunk) => {
    const previous = previousByIndex.get(chunk.index);
    if (previous && previous.text === chunk.text && (previous.heading ?? null) === (chunk.heading ?? null)) {
      unchanged.add(chunk.index);
    }
  });
  return unchanged;
}

export function keepChunkEntries<T>(record: Record<number, T>, keptIndices: Set<number>): Record<number, T> {
  return Object.fromEntries(
    Object.entries(record).filter(([chunkIndex]) => keptIndices.has(Number(chunkIndex))),
  ) as Record<number, T>;
}
