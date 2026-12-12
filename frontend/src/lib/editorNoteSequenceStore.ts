// The list a note was opened from, so the editor's Previous/Next can walk it (the triage loop)
// instead of the book. Recorded when a Notebox row opens a note; it holds the whole list in
// display order (ids and titles as listed), not just the rendered window.
//
// The sequence ends as soon as the editor shows a note that was not opened through it (Book View,
// Search, a link, a new note), when the editor closes (Back, another view) or the book changes.
// Previous/Next inside the sequence first move `currentNoteId`, then open the note, so they keep it.

import { create } from 'zustand';
import { useStore } from './store';

export type EditorNoteSequenceOrigin = 'notebox';

const ORIGIN_LABELS: Record<EditorNoteSequenceOrigin, string> = { notebox: 'Notebox' };

export interface EditorNoteSequenceEntry {
  noteId: string;
  /** The title as the list showed it, for the Previous/Next tooltips. */
  title: string;
}

export interface EditorNoteSequence {
  origin: EditorNoteSequenceOrigin;
  /** "Notebox": used in "Next in Notebox: …". */
  originLabel: string;
  bookPath: string | null;
  entries: readonly EditorNoteSequenceEntry[];
  /** The note the editor shows through this sequence. */
  currentNoteId: string;
  /** Notes that left the list since it was recorded (placed in the book, or could not be loaded). */
  leftNoteIds: ReadonlySet<string>;
  /** The list only shows notes not in the book (Notebox scope "Not in book"), so placing a note
   * takes it out of the list. */
  placedNotesLeaveList: boolean;
}

export interface EditorNoteSequenceNeighbors {
  previous: EditorNoteSequenceEntry | null;
  next: EditorNoteSequenceEntry | null;
}

interface EditorNoteSequenceState {
  sequence: EditorNoteSequence | null;
}

export const useEditorNoteSequenceStore = create<EditorNoteSequenceState>(() => ({ sequence: null }));

export interface StartEditorNoteSequenceRequest {
  origin: EditorNoteSequenceOrigin;
  entries: readonly EditorNoteSequenceEntry[];
  openedNoteId: string;
  placedNotesLeaveList: boolean;
}

/** Call right before opening `openedNoteId` from the list. */
export function startEditorNoteSequence(request: StartEditorNoteSequenceRequest) {
  ensureSequenceEndsWhenTheEditorLeavesIt();
  useEditorNoteSequenceStore.setState({
    sequence: {
      origin: request.origin,
      originLabel: ORIGIN_LABELS[request.origin],
      bookPath: useStore.getState().book?.path ?? null,
      entries: request.entries,
      currentNoteId: request.openedNoteId,
      leftNoteIds: new Set(),
      placedNotesLeaveList: request.placedNotesLeaveList,
    },
  });
}

export function endEditorNoteSequence() {
  if (useEditorNoteSequenceStore.getState().sequence) useEditorNoteSequenceStore.setState({ sequence: null });
}

/** The sequence `noteId` is shown through, or null. */
export function activeSequenceFor(noteId: string): EditorNoteSequence | null {
  const { sequence } = useEditorNoteSequenceStore.getState();
  return sequence?.currentNoteId === noteId ? sequence : null;
}

/** Previous/Next move here first, so the open that follows keeps the sequence. */
export function moveSequenceTo(noteId: string) {
  useEditorNoteSequenceStore.setState((state) => (
    state.sequence ? { sequence: { ...state.sequence, currentNoteId: noteId } } : {}
  ));
}

export function markNoteLeftSequence(noteId: string) {
  useEditorNoteSequenceStore.setState((state) => {
    if (!state.sequence || state.sequence.leftNoteIds.has(noteId)) return {};
    return { sequence: { ...state.sequence, leftNoteIds: new Set([...state.sequence.leftNoteIds, noteId]) } };
  });
}

/** The nearest entries before and after `noteId` that are still in the list. `noteId` itself may
 * have left (just placed): its position still counts. */
export function sequenceNeighborsOf(sequence: EditorNoteSequence, noteId: string): EditorNoteSequenceNeighbors {
  const index = sequence.entries.findIndex((entry) => entry.noteId === noteId);
  if (index < 0) return { previous: null, next: null };
  const stillListed = (entry: EditorNoteSequenceEntry) => !sequence.leftNoteIds.has(entry.noteId);
  return {
    previous: sequence.entries.slice(0, index).findLast(stillListed) ?? null,
    next: sequence.entries.slice(index + 1).find(stillListed) ?? null,
  };
}

let unsubscribeFromAppStore: (() => void) | null = null;

function ensureSequenceEndsWhenTheEditorLeavesIt() {
  if (unsubscribeFromAppStore) return;
  unsubscribeFromAppStore = useStore.subscribe((state, previous) => {
    const { sequence } = useEditorNoteSequenceStore.getState();
    if (!sequence) return;
    const bookChanged = (state.book?.path ?? null) !== sequence.bookPath;
    const editorClosed = previous.view === 'editor' && state.view !== 'editor';
    const openedOutsideSequence = state.editingNoteId !== previous.editingNoteId
      && state.editingNoteId !== sequence.currentNoteId;
    if (bookChanged || editorClosed || openedOutsideSequence) endEditorNoteSequence();
  });
}
