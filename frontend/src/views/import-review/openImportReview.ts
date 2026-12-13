// "Resume review" and "Review imported notes": land on Notebox ▸ This import for one batch. The
// choice goes through the per-book preferences the Notebox reads as it mounts, so this works from
// any view without the Notebox being mounted.

import { dropHeldListView } from '../../lib/heldListViewStore';
import { useStore } from '../../lib/store';
import { writeNoteboxScopePreference } from '../noteboxScopePreference';
import { writeNoteboxImportBatchPreference } from './noteboxImportBatchPreference';

export function openImportReview(batchId: string): void {
  const { book, setView } = useStore.getState();
  writeNoteboxImportBatchPreference(book, batchId);
  writeNoteboxScopePreference(book, 'this_import');
  // A held Notebox would come back on its held scope instead of the one chosen here.
  dropHeldListView();
  setView('unsorted');
}
