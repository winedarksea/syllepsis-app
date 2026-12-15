// The preview's section index: each section the split detected (an item's `category_context`),
// in reading order, with how many notes it holds now and where it starts, so a long import can be
// reviewed section by section instead of by scrolling.

import type { EditableImportItem } from './previewItemKeys';

/** Items before the first heading belong to no section. */
export const NO_SECTION_LABEL = 'Before the first heading';

export interface ImportPreviewSection {
  /** `#name`, or NO_SECTION_LABEL. */
  label: string;
  /** Position in the preview of the section's first note. */
  firstPosition: number;
  noteCount: number;
}

export function sectionLabelOf(item: EditableImportItem): string {
  return item.category_context ? `#${item.category_context}` : NO_SECTION_LABEL;
}

/** Sections in order of first appearance; empty when the split found no headings at all. */
export function importPreviewSections(items: readonly EditableImportItem[]): ImportPreviewSection[] {
  const sectionsByLabel = new Map<string, ImportPreviewSection>();
  items.forEach((item, position) => {
    const label = sectionLabelOf(item);
    const section = sectionsByLabel.get(label);
    if (section) section.noteCount += 1;
    else sectionsByLabel.set(label, { label, firstPosition: position, noteCount: 1 });
  });
  const sections = [...sectionsByLabel.values()];
  return sections.some((section) => section.label !== NO_SECTION_LABEL) ? sections : [];
}

/** The attribute PreviewItemCard carries so the index can find a card by its preview position. */
export const PREVIEW_POSITION_ATTRIBUTE = 'data-preview-position';

export function previewCardAt(container: ParentNode, position: number): HTMLElement | null {
  return container.querySelector<HTMLElement>(`[${PREVIEW_POSITION_ATTRIBUTE}="${position}"]`);
}
