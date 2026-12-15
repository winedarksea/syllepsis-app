// Runs the Notebox's note-changing actions (multi-select and the row menu's Add category, Keep as
// reference and Trash): asks for the category when one is needed, applies what was saved to the
// list, refreshes the sidebar, and reports. A full success is a toast (with Undo where it can be
// undone); anything skipped or failed opens the per-note report and stays selected for a retry.

import { useCallback, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { noteStructureMayHaveChanged } from '../../lib/bookOrderStore';
import { requestConfirmation } from '../../lib/confirmDialogStore';
import { refreshSidebarSummary } from '../../lib/sidebarRefresh';
import { showErrorToast, showToast } from '../../lib/toastStore';
import { noteListTitle } from '../../lib/utils';
import type { CategoryListing, NoteDto } from '../../types';
import {
  bulkAddCategory, bulkKeepAsReference, bulkMoveToTrash, bulkPlaceUnderHeading, bulkReportFailures,
  type NoteboxBulkReport,
} from './noteboxBulkActions';
import type { NoteboxCategoryPurpose } from './NoteboxCategoryPickerDialog';
import type { NoteboxBulkActionKind } from './NoteboxSelectionBar';
import type { useNoteboxSelection } from './useNoteboxSelection';

interface NoteboxListWrites {
  replaceNote: (updated: NoteDto, options?: { keepRowVisible?: boolean }) => void;
  removeNotes: (removedNoteIds: ReadonlySet<string>) => void;
  reloadKeepingRows: () => void;
}

interface PendingCategoryChoice {
  purpose: NoteboxCategoryPurpose;
  notes: NoteDto[];
}

function notesPhrase(count: number): string {
  return count === 1 ? '1 note' : `${count} notes`;
}

function savedNoteIds(report: NoteboxBulkReport): string[] {
  return report.entries.filter((entry) => entry.outcome === 'done').map((entry) => entry.noteId);
}

/** Undo for a Trash or Keep-as-reference pass: reverses exactly the notes it changed. */
async function undoEach(noteIds: readonly string[], undoOne: (noteId: string) => Promise<unknown>, failureText: string) {
  const failures: unknown[] = [];
  for (const noteId of noteIds) {
    try {
      await undoOne(noteId);
    } catch (error) {
      failures.push(error);
    }
  }
  if (failures.length > 0) showErrorToast(failures[0], `${failureText} (${failures.length} of ${noteIds.length})`);
}

export function useNoteboxBulkActions(
  list: NoteboxListWrites, selection: ReturnType<typeof useNoteboxSelection>,
) {
  const [pendingCategoryChoice, setPendingCategoryChoice] = useState<PendingCategoryChoice | null>(null);
  const [reportShown, setReportShown] = useState<NoteboxBulkReport | null>(null);
  const [running, setRunning] = useState(false);
  const { replaceNote, removeNotes, reloadKeepingRows } = list;
  const { selecting, replaceSelection, stopSelecting, selectedNotes } = selection;

  const finishPass = useCallback((report: NoteboxBulkReport, successMessage: string, undo?: () => void) => {
    refreshSidebarSummary();
    const failures = bulkReportFailures(report);
    if (failures.length > 0) {
      setReportShown(report);
      if (selecting) replaceSelection(failures.map((entry) => entry.noteId));
      return;
    }
    if (selecting) stopSelecting();
    showToast({
      kind: 'success',
      message: successMessage,
      action: undo ? { label: 'Undo', accessibleLabel: `Undo: ${successMessage}`, onAction: undo } : undefined,
    });
    report.warnings.forEach((warning) => showToast({ kind: 'info', message: warning }));
  }, [selecting, replaceSelection, stopSelecting]);

  /** Runs one pass; a throw means nothing was written (an unusable category), so it is a toast. */
  const runPass = useCallback(async (
    actionLabel: string, work: () => Promise<NoteboxBulkReport>,
  ): Promise<NoteboxBulkReport | null> => {
    setRunning(true);
    try {
      return await work();
    } catch (error) {
      showErrorToast(error, `Could not ${actionLabel.toLowerCase()}`);
      return null;
    } finally {
      setRunning(false);
    }
  }, []);

  const adoptSavedNotes = useCallback((report: NoteboxBulkReport, keepRowsVisible: boolean) => {
    report.entries.forEach((entry) => {
      if (entry.savedNote) replaceNote(entry.savedNote, { keepRowVisible: keepRowsVisible });
    });
  }, [replaceNote]);

  const keepAsReference = useCallback(async (notes: NoteDto[]) => {
    const report = await runPass('Keep as reference', () => bulkKeepAsReference(notes));
    if (!report) return;
    adoptSavedNotes(report, false);
    const keptIds = savedNoteIds(report);
    // Notes already kept count too (every one is now reference); Undo reverses only this pass.
    const referenceCount = report.entries.filter((entry) => entry.outcome === 'done' || entry.outcome === 'unchanged').length;
    const message = notes.length === 1
      ? `Kept "${noteListTitle(notes[0])}" as reference`
      : `Kept ${notesPhrase(referenceCount)} as reference`;
    finishPass(report, message, keptIds.length === 0 ? undefined : () => {
      void undoEach(keptIds, async (noteId) => replaceNote(await api.setNoteReferenceOnly(noteId, false)), 'Could not undo')
        .then(refreshSidebarSummary);
    });
  }, [adoptSavedNotes, finishPass, replaceNote, runPass]);

  // The row keeps its button until its write returns, so a double click must not write twice.
  const referenceWritesInFlightRef = useRef(new Set<string>());
  const setReferenceOnly = useCallback(async (note: NoteDto, referenceOnly: boolean) => {
    const writesInFlight = referenceWritesInFlightRef.current;
    if (writesInFlight.has(note.id)) return;
    writesInFlight.add(note.id);
    try {
      if (referenceOnly) {
        await keepAsReference([note]);
        return;
      }
      replaceNote(await api.setNoteReferenceOnly(note.id, false));
      refreshSidebarSummary();
    } catch (error) {
      showErrorToast(error, `Could not move ${noteListTitle(note)} back to To place`);
    } finally {
      writesInFlight.delete(note.id);
    }
  }, [keepAsReference, replaceNote]);

  const trashNotes = useCallback(async (notes: NoteDto[]) => {
    // One note is a single, undoable step; a batch asks first.
    if (notes.length > 1 && !(await requestConfirmation({
      message: `Move ${notesPhrase(notes.length)} to Trash? You can restore them from Trash.`,
      confirmLabel: 'Move to Trash',
      destructive: true,
    }))) return;
    const report = await runPass('Move to Trash', () => bulkMoveToTrash(notes));
    if (!report) return;
    const trashedIds = savedNoteIds(report);
    removeNotes(new Set(trashedIds));
    const message = notes.length === 1
      ? `Moved "${noteListTitle(notes[0])}" to Trash`
      : `Moved ${notesPhrase(trashedIds.length)} to Trash`;
    finishPass(report, message, trashedIds.length === 0 ? undefined : () => {
      void undoEach(trashedIds, (noteId) => api.restoreNote(noteId), 'Could not restore from Trash').then(() => {
        reloadKeepingRows();
        refreshSidebarSummary();
      });
    });
  }, [finishPass, reloadKeepingRows, removeNotes, runPass]);

  const chooseCategory = useCallback(async (category: Pick<CategoryListing, 'name' | 'long_name'>) => {
    const choice = pendingCategoryChoice;
    setPendingCategoryChoice(null);
    if (!choice) return;
    if (choice.purpose === 'add-category') {
      const report = await runPass(`Add category #${category.name}`, () => bulkAddCategory(choice.notes, category.name));
      if (!report) return;
      // A row given a category stays on screen even where the scope no longer includes it
      // (Uncategorized), so the writer sees what changed.
      adoptSavedNotes(report, true);
      // Notes that already carried it count too: every selected note now has the category.
      const taggedCount = report.entries.filter((entry) => entry.outcome !== 'failed' && entry.outcome !== 'skipped').length;
      finishPass(report, `Added #${category.name} to ${notesPhrase(taggedCount)}`);
      return;
    }
    const report = await runPass(`Place under ${category.long_name}`, () => (
      bulkPlaceUnderHeading(choice.notes, category.name, category.long_name)
    ));
    if (!report) return;
    adoptSavedNotes(report, false);
    noteStructureMayHaveChanged();
    finishPass(report, `Placed ${notesPhrase(savedNoteIds(report).length)} under ${category.long_name}`);
  }, [adoptSavedNotes, finishPass, pendingCategoryChoice, runPass]);

  const addCategory = useCallback((notes: NoteDto[]) => {
    setPendingCategoryChoice({ purpose: 'add-category', notes });
  }, []);

  const runSelectionAction = useCallback((action: NoteboxBulkActionKind) => {
    const notes = selectedNotes;
    if (notes.length === 0) return;
    switch (action) {
      case 'add-category':
        setPendingCategoryChoice({ purpose: 'add-category', notes });
        return;
      case 'place-under-heading':
        setPendingCategoryChoice({ purpose: 'place-under-heading', notes });
        return;
      case 'keep-as-reference':
        void keepAsReference(notes);
        return;
      case 'trash':
        void trashNotes(notes);
    }
  }, [keepAsReference, selectedNotes, trashNotes]);

  return {
    running,
    pendingCategoryChoice,
    chooseCategory,
    cancelCategoryChoice: useCallback(() => setPendingCategoryChoice(null), []),
    reportShown,
    dismissReport: useCallback(() => setReportShown(null), []),
    addCategory,
    setReferenceOnly,
    trashNotes,
    runSelectionAction,
  };
}
