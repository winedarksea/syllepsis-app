// The Notebox's "No incoming links or category" summary: core counts the orphans among the notes
// the list shows and returns their ids, so the frontend never reads the whole book to count them.
// Core builds its search cache on a cold read, so this is requested only while it is needed: the
// Filters sheet is open (for its count) or the orphan filter is on (for its ids). A plain Notebox
// open never asks. Read again when the list's include flags change or its notes are read or
// written; until the next read, the count may lag a write that added a link or a category.

import { useEffect, useState } from 'react';
import { describeError, type DescribedError } from '../lib/describeError';
import { noteboxBadgesApi } from '../lib/noteboxBadgesApi';
import type { NoteboxOrphanSummary } from '../types';

export interface NoteboxOrphanState {
  summary: NoteboxOrphanSummary | null;
  error: DescribedError | null;
}

/** `isRequested` false leaves the summary as it was and asks core nothing. */
export function useNoteboxOrphanSummary(
  includeArchived: boolean,
  includePrivate: boolean,
  listRevision: unknown,
  isRequested: boolean,
): NoteboxOrphanState {
  const [state, setState] = useState<NoteboxOrphanState>({ summary: null, error: null });
  useEffect(() => {
    if (!isRequested) return undefined;
    let current = true;
    noteboxBadgesApi.noteboxOrphans(includeArchived, includePrivate)
      .then((summary) => { if (current) setState({ summary, error: null }); })
      .catch((error: unknown) => { if (current) setState({ summary: null, error: describeError(error) }); });
    return () => { current = false; };
  }, [isRequested, includeArchived, includePrivate, listRevision]);
  return state;
}
