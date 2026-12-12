// Book View with nothing in the book. Two cases need different next steps: a book with no notes
// at all (write one), and notes waiting in the Notebox that have not been placed yet (go place
// them). The Notebox count comes from the sidebar summary already in the store; no extra IPC.

import { EmptyState } from '../../components/EmptyState';
import { createNoteAndOpenEditor } from '../../lib/createNoteAndOpenEditor';
import { useStore } from '../../lib/store';
import { showErrorToast } from '../../lib/toastStore';

export function BookViewEmptyState() {
  const notesWaitingInNotebox = useStore((state) => state.unsortedCount);
  const setView = useStore((state) => state.setView);
  const notesWaitingCountKnown = useStore((state) => state.sidebarSummaryLoaded);

  // Until the first sidebar summary lands the count reads 0, which would flash the wrong state.
  if (!notesWaitingCountKnown) return null;

  if (notesWaitingInNotebox > 0) {
    return (
      <EmptyState
        className="bv-empty-state"
        title="Your book starts here"
        description="Notes enter the book once you place them. Place a note from the Notebox to begin your first chapter."
        action={{ label: 'Open Notebox →', onClick: () => setView('unsorted') }}
      />
    );
  }
  return (
    <EmptyState
      className="bv-empty-state"
      title="Write your first note"
      description="Notes you write wait in the Notebox until you place them in the book."
      action={{
        label: 'New note',
        icon: 'add',
        onClick: () => { createNoteAndOpenEditor().catch((e) => showErrorToast(e, 'Could not create a note')); },
      }}
    />
  );
}
