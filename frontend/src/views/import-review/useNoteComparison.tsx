// Comparing notes from the Notebox: two selected notes, or a possible repeat with the note it
// repeats. The dialog sits over the list, which stays mounted, so closing it returns to the same
// group, selection and scroll position. A committed merge is applied to the list in place.

import { useCallback, useState, type ReactNode } from 'react';
import { noteStructureMayHaveChanged } from '../../lib/bookOrderStore';
import { refreshSidebarSummary } from '../../lib/sidebarRefresh';
import type { MergeNotesResult, NoteDto, PossibleRepeat } from '../../types';
import { CompareNotesDialog } from '../duplicates/CompareNotesDialog';
import { COMPARED_NOTE_COUNT, type ComparisonTarget } from '../duplicates/comparedNotes';

interface ComparisonListWrites {
  removeNotes: (removedNoteIds: ReadonlySet<string>) => void;
  reloadKeepingRows: () => void;
}

export function useNoteComparison({ removeNotes, reloadKeepingRows }: ComparisonListWrites): {
  compareNotes: (notes: readonly NoteDto[]) => void;
  compareWithMatch: (repeat: PossibleRepeat) => void;
  comparisonDialog: ReactNode;
} {
  const [target, setTarget] = useState<ComparisonTarget | null>(null);

  const compareNotes = useCallback((notes: readonly NoteDto[]) => {
    if (notes.length !== COMPARED_NOTE_COUNT) return;
    setTarget({ firstNoteId: notes[0].id, secondNoteId: notes[1].id });
  }, []);
  const compareWithMatch = useCallback((repeat: PossibleRepeat) => {
    setTarget({ firstNoteId: repeat.note_id, secondNoteId: repeat.match_note_id });
  }, []);
  const adoptMerge = useCallback((result: MergeNotesResult) => {
    removeNotes(new Set(result.trashed_source_note_ids));
    // The kept note's text changed, and links to the trashed one now point to it.
    reloadKeepingRows();
    refreshSidebarSummary();
    noteStructureMayHaveChanged();
  }, [reloadKeepingRows, removeNotes]);

  return {
    compareNotes,
    compareWithMatch,
    comparisonDialog: target && (
      <CompareNotesDialog target={target} onLinked={reloadKeepingRows} onMerged={adoptMerge} onClose={() => setTarget(null)} />
    ),
  };
}
