// The editor's Back button names where it goes: the view the note was opened from.

import { useStore, type View } from '../lib/store';
import { viewLabel } from '../lib/viewLabels';

/** Matches closeEditor: with no recorded return view, Back goes to the Notebox. */
const DEFAULT_BACK_DESTINATION_VIEW: View = 'unsorted';

/** "Back to Notebox", "Back to Book View", or "Back to <category>" for a category view. */
export function useBackDestinationLabel(): string {
  const returnView = useStore((state) => state.editorReturnView) ?? DEFAULT_BACK_DESTINATION_VIEW;
  const activeCategory = useStore((state) => state.activeCategory);
  const destinationName = returnView === 'category' && activeCategory ? activeCategory : viewLabel(returnView);
  return `Back to ${destinationName}`;
}
