// Read-only data the dialog needs when it opens: the note as stored (is it in the book, which
// categories does it carry) and the notes it can be placed after.

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { describeError } from '../lib/describeError';
import { placementApi } from '../lib/placementApi';
import type { NoteDto } from '../types';
import type { PlacementTargetNote } from '../types/placement';

export type PlacementDialogData =
  | { status: 'loading' }
  | { status: 'ready'; note: NoteDto; targets: PlacementTargetNote[] }
  | { status: 'failed'; message: string };

export function usePlacementDialogData(noteId: string): PlacementDialogData {
  const [data, setData] = useState<PlacementDialogData>({ status: 'loading' });

  useEffect(() => {
    let cancelled = false;
    setData({ status: 'loading' });
    Promise.all([api.getNote(noteId), placementApi.placementTargets(noteId)]).then(
      ([note, targets]) => {
        if (!cancelled) setData({ status: 'ready', note, targets });
      },
      (error: unknown) => {
        if (!cancelled) setData({ status: 'failed', message: describeError(error).summary });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [noteId]);

  return data;
}

/** In book = has a prior (a note or a category it follows). */
export function noteIsInBook(note: NoteDto): boolean {
  return note.prior != null;
}
