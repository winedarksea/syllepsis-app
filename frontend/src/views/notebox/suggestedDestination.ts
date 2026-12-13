// What a Notebox row's suggestion line would suggest: the best anchor, else a category the note
// does not carry yet. Null means there is no destination, so the row shows no suggestion line.

import type { NoteDto } from '../../types';
import type { CategorySuggestion, PlacementAnchor, PlacementSuggestions } from '../../types/placement';

/** What the line would suggest; null when there is no destination (the line is not shown). */
export function suggestedDestination(
  note: NoteDto, suggestion: PlacementSuggestions | undefined,
): { anchor: PlacementAnchor } | { category: CategorySuggestion } | null {
  const anchor = suggestion?.anchors[0];
  if (anchor) return { anchor };
  const category = suggestion?.category;
  if (category && !note.categories.includes(category.name)) return { category };
  return null;
}
