// Notebox: review surface for notes, by default the ones not in the book yet. The list itself
// (fetch, scope, filters, sort, held state) lives in useNoteboxList; this file lays it out and
// handles the two writes a row can start (placing via the dialog, adding a suggested category).
// The sidebar badge always reflects the not-in-book count regardless of the scope.

import { useCallback } from 'react';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { EmptyState } from '../components/EmptyState';
import { noteStructureMayHaveChanged } from '../lib/bookOrderStore';
import { startEditorNoteSequence } from '../lib/editorNoteSequenceStore';
import { refreshSidebarSummary } from '../lib/sidebarRefresh';
import { useStore } from '../lib/store';
import { noteListTitle } from '../lib/utils';
import type { NoteDto } from '../types';
import { createNoteFromNotebox } from './createNoteFromNotebox';
import { NoteboxHeader } from './NoteboxHeader';
import { NoteboxRow } from './NoteboxRow';
import { useNoteboxBadges } from './useNoteboxBadges';
import { useNoteboxList, type NoteboxEmptyReason } from './useNoteboxList';
import { usePlacementSuggestions } from './usePlacementSuggestions';
import './UnsortedQueue.css';

function NoteboxEmptyState({ reason, onResetFilters }: { reason: NoteboxEmptyReason; onResetFilters: () => void }) {
  switch (reason) {
    case 'no-notes':
      return (
        <EmptyState
          title="Write your first note"
          description="New notes wait here until you place them in the book."
          action={{
            label: 'New note',
            icon: 'add',
            onClick: createNoteFromNotebox,
          }}
        />
      );
    case 'all-in-book':
      return <EmptyState title="All caught up — every note has a place in the book" />;
    case 'no-uncategorized-notes':
      return <EmptyState title="Every note has a category" />;
    case 'filters-exclude-all':
      return (
        <EmptyState
          title="No notes match these filters"
          action={{ label: 'Reset filters', onClick: onResetFilters, primary: false }}
        />
      );
  }
}

export function UnsortedQueue() {
  const openEditor = useStore((state) => state.openEditor);
  const list = useNoteboxList();
  const { replaceNote, shownNotes, orderedNotes, scope } = list;
  const { suggestionsByNoteId, forgetSuggestion } = usePlacementSuggestions(shownNotes);
  const { badgesByNoteId, badgeConfig } = useNoteboxBadges(shownNotes);

  // The Notebox's writes change what the sidebar shows (not-in-book count, category counts), and
  // the workspace relies on them refreshing it (sidebarRefresh.ts skips the refresh on leaving).
  const handlePlaced = useCallback((placed: NoteDto) => {
    replaceNote(placed);
    forgetSuggestion(placed.id);
    refreshSidebarSummary();
    // A placed note joins the book order.
    noteStructureMayHaveChanged();
  }, [replaceNote, forgetSuggestion]);

  // The suggested category is used up. The row stays on screen even where the scope no longer
  // includes it (Uncategorized), so its "Place in book…" is still there (useNoteboxList).
  const handleCategoryAdded = useCallback((tagged: NoteDto) => {
    replaceNote(tagged, { keepRowVisible: true });
    forgetSuggestion(tagged.id);
    refreshSidebarSummary();
  }, [replaceNote, forgetSuggestion]);

  // The editor's Previous/Next then walk this list in this order (the triage loop).
  const openNoteFromList = useCallback((noteId: string) => {
    startEditorNoteSequence({
      origin: 'notebox',
      entries: orderedNotes.map((note) => ({ noteId: note.id, title: noteListTitle(note) })),
      openedNoteId: noteId,
      placedNotesLeaveList: scope === 'unsorted',
    });
    openEditor(noteId);
  }, [openEditor, orderedNotes, scope]);

  return (
    <div className="uq-root">
      <NoteboxHeader
        scope={list.scope}
        onScopeChange={list.setScope}
        shownNoteCount={list.loading || list.error ? null : list.orderedNotes.length}
        sortOrder={list.sortOrder}
        onSortOrderChange={list.setSortOrder}
        filters={list.filters}
        onFiltersChange={list.setFilters}
      />

      {list.loading ? (
        <div className="uq-state" role="status">Loading…</div>
      ) : list.error !== null ? (
        <DescribedErrorMessage className="uq-state uq-error" error={list.error} />
      ) : list.emptyReason !== null ? (
        <NoteboxEmptyState reason={list.emptyReason} onResetFilters={list.resetFilters} />
      ) : (
        <div className="uq-list" ref={list.attachScrollElement}>
          <div className="list-row-column">
            <ul className="uq-rows" role="list" aria-label="Notes">
              {shownNotes.map((note) => (
                <NoteboxRow
                  key={note.id}
                  note={note}
                  sortOrder={list.sortOrder}
                  showBookStatus={list.scope !== 'unsorted'}
                  suggestion={suggestionsByNoteId.get(note.id)}
                  badges={badgeConfig?.enabled ? badgesByNoteId.get(note.id) : undefined}
                  badgeThresholds={badgeConfig}
                  onOpen={openNoteFromList}
                  onPlaced={handlePlaced}
                  onCategoryAdded={handleCategoryAdded}
                />
              ))}
            </ul>
            {list.hasMoreRows && <div ref={list.attachSentinel} className="uq-sentinel" aria-hidden="true" />}
          </div>
        </div>
      )}
    </div>
  );
}
