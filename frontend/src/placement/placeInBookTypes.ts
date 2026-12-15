// Public contract of the "Place in book" dialog: what callers (editor Details, Notebox rows, the
// triage loop) pass to requestPlaceInBook and what they get back.

import type { NoteDto } from '../types';
import type { NoteRemoval, PlaceNoteResult, PlacementSuggestions } from '../types/placement';
import type { NeighbourProseLookup } from './neighbourProse';

/** Supplied by an open editor so a placement never races its autosave. Without one (Notebox use)
 * the dialog works from the note on disk. */
export interface PlacementEditorSession {
  /** Save unsaved editor text before the write; false = not saved, so nothing is placed. */
  saveDraftFirst(): Promise<boolean>;
  /** Run `work` with the editor's save queue held, so no autosave carrying the old `prior` can
   * land between the placement and `applyPlacedNote`. */
  runExclusive<T>(work: () => Promise<T>): Promise<T>;
  /** Adopt the note as the placement (or removal) saved it. Called inside `runExclusive`. */
  applyPlacedNote(note: NoteDto): void;
}

export type PlaceInBookMode = 'place' | 'remove';

export interface PlaceInBookRequest {
  noteId: string;
  /** Shown as "this note" until the note itself has loaded. */
  noteTitle?: string;
  /** 'remove' opens straight on "Remove from book…" (only meaningful for a note in the book). */
  initialMode?: PlaceInBookMode;
  /** Pre-fills the target (best anchor) and the "Also add category" checkbox. */
  suggestion?: PlacementSuggestions;
  editorSession?: PlacementEditorSession;
  /** Quotes the note and its new neighbours in the preview, when the caller already holds the book's text. */
  neighbourProse?: NeighbourProseLookup;
  /** Called after a successful placement, before the promise resolves. */
  onPlaced?(result: PlaceNoteResult): void;
  /** Adds a secondary "Place and next" button (triage loop). */
  offerPlaceAndNext?: boolean;
}

export type PlaceInBookOutcome =
  | { kind: 'placed'; result: PlaceNoteResult; andNext: boolean }
  | { kind: 'removed'; result: NoteRemoval }
  | { kind: 'cancelled' };

/** Supplied by an editor that was opened from a list (the triage loop), so its "Place in book…"
 * can offer "Place and next" and learn what the dialog did. */
export interface PlacementSequenceControl {
  /** A next note exists in the list: show "Place and next". */
  offerPlaceAndNext: boolean;
  /** Called once the dialog settled (after the placement was applied and the save queue released). */
  onPlacementSettled(outcome: PlaceInBookOutcome): void;
}
