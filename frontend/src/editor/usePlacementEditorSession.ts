// The editor's side of "Place in book": the dialog saves the draft first, places while the save
// queue is held, and hands the saved note back here before the queue releases. Only the
// placement fields are adopted, so a trailing save of text typed meanwhile keeps that text and
// carries the new `prior` (never the one from before the placement).

import { useMemo, useRef, type Dispatch, type MutableRefObject, type SetStateAction } from 'react';
import { noteStructureMayHaveChanged } from '../lib/bookOrderStore';
import type { PlacementEditorSession } from '../placement';
import type { NoteDto } from '../types';
import { applyPersistedPlacement, persistedPlacementOf, placementKeepingDraftCategories } from './persistedPlacement';
import type { SerializedSaver } from './serializedSave';

export interface PlacementEditorSessionDependencies {
  /** Saves unsaved editor text; false when it could not be saved. */
  saveDraftFirst: () => Promise<boolean>;
  saver: SerializedSaver;
  /** The editor's live note; the trailing save snapshots it, so it is updated synchronously. */
  noteRef: MutableRefObject<NoteDto | null>;
  /** The note as last written to disk. */
  lastPersistedNoteRef: MutableRefObject<NoteDto | null>;
  setNote: Dispatch<SetStateAction<NoteDto | null>>;
}

export function usePlacementEditorSession(dependencies: PlacementEditorSessionDependencies): PlacementEditorSession {
  const dependenciesRef = useRef(dependencies);
  dependenciesRef.current = dependencies;
  return useMemo<PlacementEditorSession>(() => ({
    saveDraftFirst: () => dependenciesRef.current.saveDraftFirst(),
    runExclusive: (work) => dependenciesRef.current.saver.runExclusive(work),
    applyPlacedNote: (savedNote) => {
      const { noteRef, lastPersistedNoteRef, setNote } = dependenciesRef.current;
      const placement = persistedPlacementOf(savedNote);
      // Read before lastPersistedNoteRef is advanced below: it tells draft-only categories apart.
      const lastPersistedBeforePlacement = lastPersistedNoteRef.current;
      const applyToDraft = (draft: NoteDto) => applyPersistedPlacement(
        draft, placementKeepingDraftCategories(placement, draft, lastPersistedBeforePlacement),
      );
      // The ref first: a save requested during the hold starts on release, before React renders.
      if (noteRef.current) noteRef.current = applyToDraft(noteRef.current);
      setNote((current) => (current ? applyToDraft(current) : current));
      if (lastPersistedNoteRef.current) {
        lastPersistedNoteRef.current = applyPersistedPlacement(lastPersistedNoteRef.current, placement);
      }
      noteStructureMayHaveChanged();
    },
  }), []);
}
