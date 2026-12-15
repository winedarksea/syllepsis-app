import type { TextImportCategorySuggestion, TextImportPreviewItem } from '../../types';

/** A preview item plus the UI-only fields the view tracks for it. */
export interface EditableImportItem extends TextImportPreviewItem {
  accepted: boolean;
  /**
   * Unique within the view's lifetime (preview generation + original position). Positions shift
   * when items are removed and backend `index` values repeat across previews, so anything that
   * refers back to items later (category suggestions) keys on this instead.
   */
  preview_item_key: string;
}

export function toEditableImportItems(
  previewItems: TextImportPreviewItem[],
  previewGeneration: number,
): EditableImportItem[] {
  return previewItems.map((item, position) => ({
    ...item,
    accepted: true,
    preview_item_key: `${previewGeneration}:${position}`,
  }));
}

/**
 * Re-keys items that become a new preview (a commit remainder, a restored draft) under
 * `previewGeneration`, so no key can collide with one from an earlier preview.
 */
export function withFreshPreviewItemKeys(
  items: EditableImportItem[],
  previewGeneration: number,
): EditableImportItem[] {
  return items.map((item, position) => ({
    ...item,
    index: position,
    preview_item_key: `${previewGeneration}:${position}`,
  }));
}

/** Adds a category to the items with `itemKeys` that lack it; a section category counts as having it. */
export function addCategoryToItems(
  items: EditableImportItem[], name: string, itemKeys: readonly string[],
): { items: EditableImportItem[]; addedCount: number } {
  const targetKeys = new Set(itemKeys);
  let addedCount = 0;
  const nextItems = items.map((item) => {
    const hasCategory = item.categories.includes(name) || item.category_context === name;
    if (!targetKeys.has(item.preview_item_key) || hasCategory) return item;
    addedCount += 1;
    return { ...item, categories: [...item.categories, name] };
  });
  return { items: nextItems, addedCount };
}

/** Strips the UI-only fields before an item is sent to the backend. */
export function toBackendImportItem(item: EditableImportItem): TextImportPreviewItem {
  const { accepted: _accepted, preview_item_key: _previewItemKey, ...backendItem } = item;
  return backendItem;
}

/** A suggestion whose backend positions were resolved to stable item keys at suggestion time. */
export interface KeyedCategorySuggestion {
  name: string;
  score: number;
  itemKeys: string[];
}

/**
 * Backend `item_indices` are positions in the array that was sent. Positions shift once an item is
 * removed, so they are translated to stable keys immediately; Apply then only touches the notes
 * the suggestion was computed for, and removed notes simply drop out of the count.
 */
export function keySuggestionsByItem(
  suggestions: TextImportCategorySuggestion[],
  itemKeysAtRequest: string[],
): KeyedCategorySuggestion[] {
  return suggestions.map((suggestion) => ({
    name: suggestion.name,
    score: suggestion.score,
    itemKeys: suggestion.item_indices
      .map((position) => itemKeysAtRequest[position])
      .filter((key): key is string => key !== undefined),
  }));
}
