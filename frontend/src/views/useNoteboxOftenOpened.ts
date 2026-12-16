// The notes opened often on this device, for the Notebox's "Often opened on this device" filter.
// Read only while it is needed: the Filters sheet is open (for its threshold and count) or the
// filter is on (for its ids). Read again when the list's notes are.

import { useEffect, useState } from 'react';
import { describeError, type DescribedError } from '../lib/describeError';
import { noteboxBadgesApi } from '../lib/noteboxBadgesApi';
import type { NoteboxOftenOpenedSummary } from '../types';

export interface NoteboxOftenOpenedState {
  summary: NoteboxOftenOpenedSummary | null;
  error: DescribedError | null;
}

export function useNoteboxOftenOpened(listRevision: unknown, isRequested: boolean): NoteboxOftenOpenedState {
  const [state, setState] = useState<NoteboxOftenOpenedState>({ summary: null, error: null });
  useEffect(() => {
    if (!isRequested) return undefined;
    let current = true;
    noteboxBadgesApi.noteboxOftenOpened()
      .then((summary) => { if (current) setState({ summary, error: null }); })
      .catch((error: unknown) => { if (current) setState({ summary: null, error: describeError(error) }); });
    return () => { current = false; };
  }, [isRequested, listRevision]);
  return state;
}
