// Notebox: the review surface for notes. Scopes are Recent (every active note), To place (waiting
// for a place in the book; the sidebar badge counts these), Uncategorized and This import (one
// import's notes still to review, grouped), remembered per book.
// The list itself (fetch, scope, filters, sort, held state) lives in useNoteboxList; this file
// lays it out and wires the rows' writes: placing (with "Place and next"), a task's status, the
// suggested category, and the row menu / multi-select actions (useNoteboxBulkActions).

import { Fragment, useCallback, useMemo, useRef } from 'react';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { EmptyState } from '../components/EmptyState';
import { noteStructureMayHaveChanged } from '../lib/bookOrderStore';
import { startEditorNoteSequence } from '../lib/editorNoteSequenceStore';
import { refreshSidebarSummary } from '../lib/sidebarRefresh';
import { useStore } from '../lib/store';
import { noteListTitle } from '../lib/utils';
import type { NoteDto } from '../types';
import { createNoteFromNotebox } from './createNoteFromNotebox';
import { importReviewGroupHeadings } from './import-review/noteboxImportGroups';
import { useNoteComparison } from './import-review/useNoteComparison';
import { NoteboxImportReviewBar } from './import-review/NoteboxImportReviewBar';
import { NoteboxBulkReportDialog } from './notebox/NoteboxBulkReportDialog';
import { NoteboxCategoryPickerDialog } from './notebox/NoteboxCategoryPickerDialog';
import { NoteboxCategoryFocusChip } from './notebox/NoteboxCategoryFocusChip';
import type { NoteboxRowActions } from './notebox/noteboxRowActions';
import { NoteboxSelectionBar } from './notebox/NoteboxSelectionBar';
import { useNoteboxBulkActions } from './notebox/useNoteboxBulkActions';
import { useNoteboxPlacementFlow } from './notebox/useNoteboxPlacementFlow';
import { useNoteboxSelection } from './notebox/useNoteboxSelection';
import { useRowDeparture } from './notebox/useRowDeparture';
import { NoteboxHeader } from './NoteboxHeader';
import { NoteboxSourceFilterChip } from './notebox/NoteboxSourceFilterChip';
import { NoteboxRow } from './NoteboxRow';
import { DEFAULT_NOTEBOX_SCOPE, NOTEBOX_SCOPES, noteboxScopeListsNotesAwaitingPlacement, type NoteboxScope } from './noteboxOptions';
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
    case 'nothing-to-place':
      return <EmptyState title="All caught up — nothing is waiting for a place in the book" />;
    case 'no-uncategorized-notes':
      return <EmptyState title="Every note has a category" />;
    case 'no-imports':
      return (
        <EmptyState
          title="No imports to review"
          description="Notes you bring in through Note Import can be sorted here, one import at a time."
          action={{ label: 'Import notes', icon: 'upload_file', onClick: () => useStore.getState().setView('text_import') }}
        />
      );
    case 'import-sorted':
      return <EmptyState title="Everything from this import is sorted" />;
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
  const categories = useStore((state) => state.categories);
  const list = useNoteboxList();
  const { replaceNote, shownNotes, orderedNotes, scope } = list;
  const { suggestionsByNoteId, forgetSuggestion } = usePlacementSuggestions(
    shownNotes, noteboxScopeListsNotesAwaitingPlacement(scope),
  );
  const { badgesByNoteId, badgeConfig } = useNoteboxBadges(shownNotes);
  const selection = useNoteboxSelection(orderedNotes);
  const bulk = useNoteboxBulkActions(list, selection);
  const { compareNotes, compareWithMatch, comparisonDialog } = useNoteComparison(list);
  const viewRef = useRef<HTMLDivElement>(null);
  const { listHandlers } = useRowDeparture(viewRef, orderedNotes, list.listSetupKey);

  // The Notebox's writes change what the sidebar shows (To place count, category counts), and
  // the workspace relies on them refreshing it (sidebarRefresh.ts skips the refresh on leaving).
  const handlePlaced = useCallback((placed: NoteDto) => {
    replaceNote(placed);
    forgetSuggestion(placed.id);
    refreshSidebarSummary();
    // A placed note joins the book order.
    noteStructureMayHaveChanged();
  }, [replaceNote, forgetSuggestion]);
  const placeNote = useNoteboxPlacementFlow({ orderedNotes, suggestionsByNoteId, onPlaced: handlePlaced });

  // A status change or an accepted suggested category: the row stays on screen even where the
  // scope no longer includes it (Uncategorized), so the writer sees what changed.
  const adoptRowWrite = useCallback((updated: NoteDto) => {
    replaceNote(updated, { keepRowVisible: true });
    forgetSuggestion(updated.id);
    refreshSidebarSummary();
  }, [replaceNote, forgetSuggestion]);
  const { reloadKeepingRows } = list;
  const adoptFinishedWithFollowUp = useCallback((original: NoteDto) => {
    adoptRowWrite(original);
    reloadKeepingRows();
  }, [adoptRowWrite, reloadKeepingRows]);

  // The editor's Previous/Next then walk this list in this order (the triage loop).
  const openNoteFromList = useCallback((noteId: string) => {
    startEditorNoteSequence({
      origin: 'notebox',
      entries: orderedNotes.map((note) => ({ noteId: note.id, title: noteListTitle(note) })),
      openedNoteId: noteId,
      placedNotesLeaveList: noteboxScopeListsNotesAwaitingPlacement(scope),
    });
    openEditor(noteId);
  }, [openEditor, orderedNotes, scope]);

  const { addCategory, setReferenceOnly, trashNotes } = bulk;
  const { startSelecting, toggleSelected } = selection;
  const rowActions = useMemo<NoteboxRowActions>(() => ({
    openNote: openNoteFromList,
    placeNote: (note) => { void placeNote(note); },
    addCategory,
    setReferenceOnly: (note, referenceOnly) => { void setReferenceOnly(note, referenceOnly); },
    trashNotes: (notes) => { void trashNotes(notes); },
    startSelecting,
    toggleSelected,
    adoptRowWrite,
    adoptFinishedWithFollowUp,
  }), [
    openNoteFromList, placeNote, addCategory, setReferenceOnly, trashNotes, startSelecting, toggleSelected, adoptRowWrite,
    adoptFinishedWithFollowUp,
  ]);

  const listReady = !list.loading && list.error === null && list.emptyReason === null;
  const { importReview, setScope } = list;
  const groupHeadings = useMemo(() => (
    scope === 'this_import'
      ? importReviewGroupHeadings(orderedNotes, importReview.possibleRepeats, importReview.categoryLabel)
      : null
  ), [scope, orderedNotes, importReview.possibleRepeats, importReview.categoryLabel]);
  // This import is offered once the book has an import (or while it is the chosen scope).
  const availableScopes = useMemo(() => (Object.keys(NOTEBOX_SCOPES) as NoteboxScope[]).filter(
    (candidate) => candidate !== 'this_import' || importReview.batches.length > 0 || scope === 'this_import',
  ), [importReview.batches.length, scope]);
  const { chooseBatch: chooseImportBatch } = importReview;
  const resumeImportReview = useCallback((batchId: string) => {
    chooseImportBatch(batchId);
    setScope('this_import');
  }, [chooseImportBatch, setScope]);
  return (
    <div className="uq-root" ref={viewRef}>
      {/* Selection takes over the header at the same height, so starting it moves nothing. */}
      {selection.selecting ? (
        <NoteboxSelectionBar
          selectedCount={selection.selectedNotes.length}
          allListedSelected={selection.allListedSelected}
          running={bulk.running}
          onSelectAll={selection.selectAllListed}
          onAction={bulk.runSelectionAction}
          onCompare={() => compareNotes(selection.selectedNotes)}
          onDone={selection.stopSelecting}
        />
      ) : (
        <NoteboxHeader
          scope={list.scope}
          availableScopes={availableScopes}
          onScopeChange={list.setScope}
          shownNoteCount={list.loading || list.error ? null : list.orderedNotes.length}
          sortOrder={list.sortOrder}
          onSortOrderChange={list.setSortOrder}
          filters={list.filters}
          onFiltersChange={list.setFilters}
          onStartSelecting={() => startSelecting()}
          selectAvailable={listReady}
          orphanCount={list.orphanCountInScope}
          oftenOpenedRule={list.oftenOpenedRule}
          filtersOpen={list.filtersSheetOpen}
          onFiltersOpenChange={list.setFiltersSheetOpen}
        />
      )}
      {list.focusedCategory !== null && <NoteboxCategoryFocusChip category={list.focusedCategory} />}
      <NoteboxImportReviewBar
        scope={scope}
        batches={importReview.batches}
        shownBatch={importReview.shownBatch}
        unresolvedQuestionCount={importReview.unresolvedQuestionCount}
        onChooseBatch={chooseImportBatch}
        onResumeReview={resumeImportReview}
        onResumeLater={() => setScope(DEFAULT_NOTEBOX_SCOPE)}
      />
      <NoteboxSourceFilterChip filters={list.filters} onFiltersChange={list.setFilters} />

      {list.loading ? (
        <div className="uq-state" role="status">Loading…</div>
      ) : list.error !== null ? (
        <DescribedErrorMessage className="uq-state uq-error" error={list.error} />
      ) : list.emptyReason !== null ? (
        <NoteboxEmptyState reason={list.emptyReason} onResetFilters={list.resetFilters} />
      ) : (
        <div className="uq-list" ref={list.attachScrollElement}>
          <div className="list-row-column">
            <ul className="uq-rows" role="list" aria-label="Notes" {...listHandlers}>
              {shownNotes.map((note) => {
                const groupHeading = groupHeadings?.get(note.id);
                return (
                  <Fragment key={note.id}>
                    {groupHeading && (
                      <li className="import-review-group-heading">
                        <span>{groupHeading.label}</span>
                        <span className="import-review-group-heading__count">{groupHeading.noteCount}</span>
                      </li>
                    )}
                    <NoteboxRow
                      note={note}
                      sortOrder={list.sortOrder}
                      scope={scope}
                      suggestion={suggestionsByNoteId.get(note.id)}
                      badges={badgeConfig?.enabled ? badgesByNoteId.get(note.id) : undefined}
                      badgeThresholds={badgeConfig}
                      selecting={selection.selecting}
                      selected={selection.selectedNoteIds.has(note.id)}
                      actions={rowActions}
                      possibleRepeat={scope === 'this_import' ? importReview.possibleRepeats.get(note.id) : undefined}
                      onComparePair={compareWithMatch}
                    />
                  </Fragment>
                );
              })}
            </ul>
            {list.hasMoreRows && <div ref={list.attachSentinel} className="uq-sentinel" aria-hidden="true" />}
          </div>
        </div>
      )}

      {bulk.pendingCategoryChoice && (
        <NoteboxCategoryPickerDialog
          purpose={bulk.pendingCategoryChoice.purpose}
          noteCount={bulk.pendingCategoryChoice.notes.length}
          categories={categories}
          onChoose={(category) => { void bulk.chooseCategory(category); }}
          onDismiss={bulk.cancelCategoryChoice}
        />
      )}
      {comparisonDialog}
      {bulk.reportShown && <NoteboxBulkReportDialog report={bulk.reportShown} onDismiss={bulk.dismissReport} />}
    </div>
  );
}
