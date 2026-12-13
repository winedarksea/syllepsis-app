// The Notebox empty state's "New note": the same creation as the New note menu (lib/newNoteActions).

import { createNewNoteOfType } from '../lib/newNoteActions';

export function createNoteFromNotebox(): void {
  createNewNoteOfType();
}
