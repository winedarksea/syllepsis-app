// The Notebox's "New note" (header and empty state). Duplicate clicks share one creation through
// createNoteAndOpenEditor's in-flight guard; a failure is shown as a toast.

import { createNoteAndOpenEditor } from '../lib/createNoteAndOpenEditor';
import { showErrorToast } from '../lib/toastStore';

export function createNoteFromNotebox(): void {
  createNoteAndOpenEditor().catch((error) => showErrorToast(error, 'Could not create a note'));
}
