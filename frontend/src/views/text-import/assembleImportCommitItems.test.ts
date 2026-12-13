import { describe, expect, it } from 'vitest';
import type { TextImportLlmChunk } from '../../types';
import { assembleImportCommitItems } from './assembleImportCommitItems';
import { toEditableImportItems } from './previewItemKeys';
import { job, previewItem } from './textImportTestFixtures';

function pagedItem(index: number, pageStart: number | null, pageEnd: number | null) {
  return { ...previewItem(index, `Item ${index}`), page_start: pageStart, page_end: pageEnd };
}

function chunkOver(itemIndices: number[]): TextImportLlmChunk {
  return { index: 0, heading: null, text: 'chunk text', item_indices: itemIndices, warnings: [] };
}

function commitWithAiChunk(previewItems: ReturnType<typeof pagedItem>[]) {
  const items = toEditableImportItems(previewItems, 1);
  const chunk = chunkOver(previewItems.map((_, position) => position));
  return assembleImportCommitItems({
    items,
    chunkByPosition: new Map(previewItems.map((_, position) => [position, chunk])),
    chunkSides: { 0: 'ai' },
    llmJobs: { 0: job('complete', ['First proposal', 'Second proposal']) },
    proposalChecks: {},
  });
}

describe('assembleImportCommitItems page ranges', () => {
  it('gives each AI proposal the page range of the chunk it replaces', () => {
    const entries = commitWithAiChunk([pagedItem(0, 13, 13), pagedItem(1, 12, 12), pagedItem(2, 14, 15)]);
    expect(entries.map((entry) => entry.source.kind)).toEqual(['ai_proposal', 'ai_proposal']);
    for (const entry of entries) {
      expect(entry.item.page_start).toBe(12);
      expect(entry.item.page_end).toBe(15);
    }
  });

  it('leaves AI proposals without pages when the chunk came from a non-paged source', () => {
    const entries = commitWithAiChunk([pagedItem(0, null, null), pagedItem(1, null, null)]);
    for (const entry of entries) {
      expect(entry.item.page_start).toBeNull();
      expect(entry.item.page_end).toBeNull();
    }
  });
});
