// "Everything from this source": a source badge anywhere (Notebox row, Search row, editor heading)
// asks the Notebox to list that source's notes. The request waits here until the Notebox applies
// it, which works whether the Notebox is already on screen or mounts because of the request.

import { useEffect, type Dispatch, type SetStateAction } from 'react';
import { create } from 'zustand';
import { sourceTitleLabel } from '../../lib/noteSource';
import { useStore } from '../../lib/store';
import type { NoteProvenanceFilter, SourceOrigin } from '../../types';
import { DEFAULT_NOTEBOX_FILTERS, type NoteboxFilters, type NoteboxScope, type NoteboxSourceFilter } from '../noteboxOptions';

/** Recent lists every active note, so a source's placed and unplaced notes all show. */
const SOURCE_LISTING_SCOPE: NoteboxScope = 'recent';

type NoteboxSourceListingRequest = Pick<NoteboxSourceFilter, 'sourceId' | 'title'>;

interface NoteboxSourceFilterRequestState {
  pendingSourceFilter: NoteboxSourceListingRequest | null;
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

/**
 * The filters for listing one source. Filters that would hide some of its notes are cleared and
 * archived notes are shown, so the list really is everything from the source. Notes in private
 * categories stay behind the writer's own Private setting: a badge press is not a choice to
 * reveal them on screen.
 */
export function filtersForSourceListing(
  request: NoteboxSourceListingRequest,
  currentFilters: NoteboxFilters,
): NoteboxFilters {
  return {
    ...DEFAULT_NOTEBOX_FILTERS,
    includePrivate: currentFilters.includePrivate,
    includeArchived: true,
    fromSource: { ...request, includeArchivedBeforeListing: currentFilters.includeArchived },
  };
}

/** Leaves a source listing: drops the source and puts the archived setting back as it was. */
export function filtersWithoutSourceListing(filters: NoteboxFilters): NoteboxFilters {
  if (!filters.fromSource) return filters;
  return { ...filters, includeArchived: filters.fromSource.includeArchivedBeforeListing, fromSource: null };
}

/** Chooses "Show: …". My notes has nothing from any source, so it leaves a source listing rather
 * than showing an empty list. */
export function filtersWithProvenance(filters: NoteboxFilters, provenance: NoteProvenanceFilter): NoteboxFilters {
  return { ...(provenance === 'own_notes' ? filtersWithoutSourceListing(filters) : filters), provenance };
}

/**
 * Applies a pending request to the Notebox list. The scope switch is not remembered as the book's
 * preferred scope: the badge is a one-off jump, not a choice of how to open the Notebox.
 */
export function useNoteboxSourceFilterRequest(
  applyFilters: Dispatch<SetStateAction<NoteboxFilters>>,
  applyScopeForThisVisit: (scope: NoteboxScope) => void,
) {
  const pendingSourceFilter = useNoteboxSourceFilterRequestStore((state) => state.pendingSourceFilter);
  useEffect(() => {
    if (!pendingSourceFilter) return;
    applyFilters((currentFilters) => filtersForSourceListing(pendingSourceFilter, currentFilters));
    applyScopeForThisVisit(SOURCE_LISTING_SCOPE);
    useNoteboxSourceFilterRequestStore.setState({ pendingSourceFilter: null });
  }, [applyFilters, applyScopeForThisVisit, pendingSourceFilter]);
}

/** Test seam: drop any request a test left behind. */
export function resetNoteboxSourceFilterRequestForTests() {
  useNoteboxSourceFilterRequestStore.setState({ pendingSourceFilter: null });
}
