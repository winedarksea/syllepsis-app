// A large preview as groups: one per detected section, or runs of neighbouring notes when the text
// has no headings. The writer reads counts and where each group starts and ends, opens one group
// at a time, and only that group's cards are rendered, so hundreds of notes stay quick.

import { importPreviewSections, sectionLabelOf } from './importSectionIndex';
import type { EditableImportItem } from './previewItemKeys';

export const IMPORT_PREVIEW_GROUPS_CONFIG = {
  /** Previews with more notes than this open as groups; shorter ones list every card. */
  listEveryNoteUpTo: 60,
  /** Notes per group when the text has no headings to group by. */
  notesPerRun: 50,
  /** Cards rendered at once in an open group; "Show more" adds as many again. */
  cardsPerStep: 50,
  boundaryTitleMaxCharacters: 80,
} as const;

export interface PositionedImportItem {
  item: EditableImportItem;
  /** Index in the whole preview, which edits and removals are addressed by. */
  position: number;
}

export interface ImportPreviewGroup {
  key: string;
  label: string;
  members: PositionedImportItem[];
}

export function importPreviewGroups(items: readonly EditableImportItem[]): ImportPreviewGroup[] {
  const hasSections = importPreviewSections(items).length > 0;
  const groupsByKey = new Map<string, ImportPreviewGroup>();
  items.forEach((item, position) => {
    const runNumber = Math.floor(position / IMPORT_PREVIEW_GROUPS_CONFIG.notesPerRun);
    const key = hasSections ? sectionLabelOf(item) : `run:${runNumber}`;
    const group = groupsByKey.get(key);
    if (group) group.members.push({ item, position });
    else groupsByKey.set(key, { key, label: key, members: [{ item, position }] });
  });
  const groups = [...groupsByKey.values()];
  if (hasSections) return groups;
  return groups.map((group) => ({
    ...group, label: `Notes ${group.members[0].position + 1}–${group.members[group.members.length - 1].position + 1}`,
  }));
}

/** What a note is called where its group starts or ends: its title, else its first line. */
export function boundaryTitle(item: EditableImportItem): string {
  const text = item.title.trim() || item.body.trim().split('\n', 1)[0] || 'Untitled';
  const { boundaryTitleMaxCharacters } = IMPORT_PREVIEW_GROUPS_CONFIG;
  const characters = Array.from(text);
  return characters.length > boundaryTitleMaxCharacters
    ? `${characters.slice(0, boundaryTitleMaxCharacters).join('')}…`
    : text;
}
