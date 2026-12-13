// Opens the Place in book dialog for the editor's note (the property strip's position control).
// Nothing here writes: the dialog's explicit commit is the only writer, and it saves the editor
// draft first through `editorSession`.

import { useState } from 'react';
import { displayTitle } from '../lib/utils';
import { placementApi } from '../lib/placementApi';
import {
  requestPlaceInBook, type PlaceInBookMode, type PlacementEditorSession, type PlacementSequenceControl,
} from '../placement';
import type { NoteDto } from '../types';
import type { PlacementSuggestions } from '../types/placement';

export interface PlaceInBookDialogOptions {
  note: NoteDto;
  /** The title as typed in the editor (the saved `note.title` may lag behind it). */
  liveTitle: string;
  editorSession: PlacementEditorSession;
  /** Triage loop: offers "Place and next" and hears the dialog's outcome. */
  placementSequence?: PlacementSequenceControl;
}

export interface PlaceInBookDialogControl {
  /** True while a dialog this control opened is showing; callers disable their buttons. */
  dialogOpen: boolean;
  /** Reads the note's placement suggestion to pre-fill the dialog, then opens it. A locked note
   * has none (it is outside the search corpus); a failed read opens the dialog without one. */
  openPlaceInBookDialog: (initialMode: PlaceInBookMode) => void;
}

async function readSuggestion(note: NoteDto): Promise<PlacementSuggestions | null> {
  if (note.pin_locked) return null;
  try {
    return (await placementApi.placementSuggestions([note.id]))[0] ?? null;
  } catch {
    return null;
  }
}

export function usePlaceInBookDialog({
  note, liveTitle, editorSession, placementSequence,
}: PlaceInBookDialogOptions): PlaceInBookDialogControl {
  // One dialog request at a time from each caller.
  const [dialogOpen, setDialogOpen] = useState(false);

  // Read on demand, not on note open: suggestions run a similarity search, and most opens never
  // place the note.
  const openPlaceInBookDialog = (initialMode: PlaceInBookMode) => {
    setDialogOpen(true);
    const noteTitle = displayTitle(liveTitle, note.summary, note.body);
    void readSuggestion(note)
      .then((suggestion) => requestPlaceInBook({
        noteId: note.id,
        noteTitle,
        initialMode,
        suggestion: suggestion ?? undefined,
        editorSession,
        offerPlaceAndNext: placementSequence?.offerPlaceAndNext,
      }))
      .then((settled) => placementSequence?.onPlacementSettled(settled))
      .finally(() => setDialogOpen(false));
  };

  return { dialogOpen, openPlaceInBookDialog };
}
