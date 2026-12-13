// One human label per view: the sidebar navigation and "Back to …" buttons name a view the same way.

import type { View } from './store';

/** `category` is generic: where the open category is known, name it instead ("Back to Garden"). */
export const VIEW_LABELS: Record<View, string> = {
  book: 'Book View',
  unsorted: 'Notebox',
  tasks: 'Tasks',
  category: 'Category',
  editor: 'Note',
  search: 'Search',
  graph: 'Graph',
  worlds: 'Worlds',
  privacy: 'Privacy',
  packs: 'Packs',
  text_import: 'Note Import',
  style_cards: 'Style Cards',
  stats: 'Statistics',
  diagnostics: 'Diagnostics',
  duplicate_review: 'Duplicate Review',
  trash: 'Trash',
  settings: 'Settings',
};

export function viewLabel(view: View): string {
  return VIEW_LABELS[view];
}
