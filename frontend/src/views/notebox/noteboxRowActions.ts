// What a Notebox row can ask of the list, and the row's "More actions" menu built from it. The
// menu holds every per-note action; only To place also shows "Keep as reference" and "Place in
// book…" directly on the row.

import type { OverflowMenuEntry } from '../../components/OverflowMenu';
import type { NoteDto } from '../../types';
import { noteAwaitsPlacement, notePlaceableFromNotebox } from '../noteboxNoteState';

export interface NoteboxRowActions {
  openNote: (noteId: string) => void;
  /** Opens the "Place in book" dialog (with "Place and next" when a later row can be placed). */
  placeNote: (note: NoteDto) => void;
  /** Opens the category picker for these notes. */
  addCategory: (notes: NoteDto[]) => void;
  setReferenceOnly: (note: NoteDto, referenceOnly: boolean) => void;
  trashNotes: (notes: NoteDto[]) => void;
  /** Enters multi-select with this row selected. */
  startSelecting: (noteId: string) => void;
  toggleSelected: (noteId: string) => void;
  /** The row wrote the note itself (status, suggested category); keep its row on screen. */
  adoptRowWrite: (updated: NoteDto) => void;
  /** The row finished its task with a follow-up: adopt the closed original and read the list
   * again so the new follow-up shows. */
  adoptFinishedWithFollowUp: (original: NoteDto) => void;
}

export function noteboxRowMenuItems(note: NoteDto, actions: NoteboxRowActions): OverflowMenuEntry[] {
  const referenceToggle: OverflowMenuEntry[] = [];
  // An in-book note has nothing to go back to; To place only lists notes outside the book.
  if (note.metadata.lifecycle?.reference_only && !note.sorted) {
    referenceToggle.push({
      key: 'back-to-place', label: 'Back to To place', icon: 'inbox',
      onSelect: () => actions.setReferenceOnly(note, false),
    });
  } else if (noteAwaitsPlacement(note)) {
    referenceToggle.push({
      key: 'keep-as-reference', label: 'Keep as reference', icon: 'bookmark',
      onSelect: () => actions.setReferenceOnly(note, true),
    });
  }
  return [
    ...(notePlaceableFromNotebox(note)
      ? [{ key: 'place', label: 'Place in book…', icon: 'move_down', onSelect: () => actions.placeNote(note) }]
      : []),
    { key: 'add-category', label: 'Add category…', icon: 'label', onSelect: () => actions.addCategory([note]) },
    ...referenceToggle,
    { key: 'select', label: 'Select', icon: 'check_box', onSelect: () => actions.startSelecting(note.id) },
    { type: 'separator', key: 'before-trash' },
    { key: 'trash', label: 'Move to Trash', icon: 'delete', danger: true, onSelect: () => actions.trashNotes([note]) },
  ];
}
