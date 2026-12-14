// Multi-select state for the Notebox. Selection is by note id and only ever names notes still in
// the list: an id that left (trashed, filtered out, scope changed) is dropped, so a bulk action
// never reaches a note the writer can no longer see.

import { useCallback, useMemo, useState } from 'react';
import type { NoteDto } from '../../types';
import { useBackLayer } from '../../lib/backLayers';

const NO_SELECTED_NOTE_IDS: ReadonlySet<string> = new Set();

export function useNoteboxSelection(listedNotes: readonly NoteDto[]) {
  const [selecting, setSelecting] = useState(false);
  const [chosenNoteIds, setChosenNoteIds] = useState<ReadonlySet<string>>(NO_SELECTED_NOTE_IDS);

  const listedNoteIds = useMemo(() => new Set(listedNotes.map((note) => note.id)), [listedNotes]);
  const selectedNotes = useMemo(
    () => (selecting ? listedNotes.filter((note) => chosenNoteIds.has(note.id)) : []),
    [selecting, listedNotes, chosenNoteIds],
  );
  const selectedNoteIds = useMemo(() => new Set(selectedNotes.map((note) => note.id)), [selectedNotes]);

  const startSelecting = useCallback((initialNoteId?: string) => {
    setSelecting(true);
    setChosenNoteIds(initialNoteId ? new Set([initialNoteId]) : NO_SELECTED_NOTE_IDS);
  }, []);
  const stopSelecting = useCallback(() => {
    setSelecting(false);
    setChosenNoteIds(NO_SELECTED_NOTE_IDS);
  }, []);
  // Android Back leaves selection mode (clearing the selection) before it leaves the view.
  useBackLayer(selecting, stopSelecting);
  const toggleSelected = useCallback((noteId: string) => {
    setChosenNoteIds((previous) => {
      const next = new Set(previous);
      if (!next.delete(noteId)) next.add(noteId);
      return next;
    });
  }, []);
  /** After a bulk action: keep only these (the notes that failed), so a retry targets them. */
  const replaceSelection = useCallback((noteIds: Iterable<string>) => {
    setChosenNoteIds(new Set(noteIds));
  }, []);
  const selectAllListed = useCallback(() => setChosenNoteIds(new Set(listedNoteIds)), [listedNoteIds]);

  return {
    selecting,
    selectedNotes,
    selectedNoteIds,
    allListedSelected: selecting && listedNoteIds.size > 0 && selectedNotes.length === listedNoteIds.size,
    startSelecting,
    stopSelecting,
    toggleSelected,
    replaceSelection,
    selectAllListed,
  };
}
