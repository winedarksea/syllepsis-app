import { describe, expect, it } from 'vitest';
import type { TextImportPreviewItem } from '../../types';
import { addCategoryToItems, toBackendImportItem, toEditableImportItems } from './previewItemKeys';

function pdfPreviewItem(pageStart: number, pageEnd: number): TextImportPreviewItem {
  return {
    index: 0,
    title: 'Methods',
    body: 'Methods text.',
    block_kind: 'paragraph',
    category_context: null,
    intended_prior: null,
    warnings: [],
    categories: [],
    parent_index: null,
    depth: 0,
    page_start: pageStart,
    page_end: pageEnd,
  };
}

describe('preview item round trip', () => {
  it('keeps the page range a PDF preview assigned when the item is sent back to commit', () => {
    const [editable] = toEditableImportItems([pdfPreviewItem(12, 13)], 1);
    const backendItem = toBackendImportItem({ ...editable, title: 'Edited title' });
    expect(backendItem.page_start).toBe(12);
    expect(backendItem.page_end).toBe(13);
    expect(backendItem).not.toHaveProperty('preview_item_key');
  });
});

describe('adding a category to preview items', () => {
  it('counts only the notes that did not have it yet', () => {
    const items = toEditableImportItems([
      { ...pdfPreviewItem(1, 1), categories: ['cables'] },
      { ...pdfPreviewItem(2, 2), category_context: 'cables' },
      pdfPreviewItem(3, 3),
      pdfPreviewItem(4, 4),
    ], 1);
    const { items: nextItems, addedCount } = addCategoryToItems(items, 'cables', ['1:0', '1:1', '1:2']);
    expect(addedCount).toBe(1);
    expect(nextItems.map((item) => item.categories)).toEqual([['cables'], [], ['cables'], []]);
  });
});
