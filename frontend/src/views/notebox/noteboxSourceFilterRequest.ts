// "Everything from this source": a source badge anywhere (Notebox row, Search row, editor heading)
// asks the Notebox to list that source's notes. The request waits here until the Notebox applies
// it, which works whether the Notebox is already on screen or mounts because of the request.

import { useEffect } from 'react';
import { create } from 'zustand';
import { sourceTitleLabel } from '../../lib/noteSource';
import { useStore } from '../../lib/store';
import type { SourceOrigin } from '../../types';
import { DEFAULT_NOTEBOX_FILTERS, type NoteboxFilters, type NoteboxScope, type NoteboxSourceFilter } from '../noteboxOptions';

/** Recent lists every active note, so a source's placed and unplaced notes all show. */
const SOURCE_LISTING_SCOPE: NoteboxScope = 'recent';

interface NoteboxSourceFilterRequestState {
  pendingSourceFilter: NoteboxSourceFilter | null;
}

const useNoteboxSourceFilterRequestStore = create<NoteboxSourceFilterRequestState>(() => ({
  pendingSourceFilter: null,
}));

/** Opens the Notebox listing every note from `source`. */
export function showNotesFromSource(source: Pick<SourceOrigin, 'source_id' | 'title'>) {
  useNoteboxSourceFilterRequestStore.setState({
    pendingSourceFilter: { sourceId: source.source_id, title: sourceTitleLabel(source) },
  });
  useStore.getState().setView('unsorted');
}

/** The filters for listing one source: other filters are cleared so none hides its notes. */
export function filtersForSourceListing(sourceFilter: NoteboxSourceFilter): NoteboxFilters {
  return { ...DEFAULT_NOTEBOX_FILTERS, fromSource: sourceFilter };
}

/**
 * Applies a pending request to the Notebox list. The scope switch is not remembered as the book's
 * preferred scope: the badge is a one-off jump, not a choice of how to open the Notebox.
 */
export function useNoteboxSourceFilterRequest(
  applyFilters: (filters: NoteboxFilters) => void,
  applyScopeForThisVisit: (scope: NoteboxScope) => void,
) {
  const pendingSourceFilter = useNoteboxSourceFilterRequestStore((state) => state.pendingSourceFilter);
  useEffect(() => {
    if (!pendingSourceFilter) return;
    applyFilters(filtersForSourceListing(pendingSourceFilter));
    applyScopeForThisVisit(SOURCE_LISTING_SCOPE);
    useNoteboxSourceFilterRequestStore.setState({ pendingSourceFilter: null });
  }, [applyFilters, applyScopeForThisVisit, pendingSourceFilter]);
}

/** Test seam: drop any request a test left behind. */
export function resetNoteboxSourceFilterRequestForTests() {
  useNoteboxSourceFilterRequestStore.setState({ pendingSourceFilter: null });
}
