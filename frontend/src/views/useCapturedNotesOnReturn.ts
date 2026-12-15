// Back on a category page after its "New in …": make sure the writer can find what they wrote.
// The held list predates the note and its refresh waits for idle time, so the stored note is read
// and added at once, its row is marked and scrolled to; a note the list will not show (category
// removed, hidden, archived) is explained in a toast instead.

import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';
import { api, LIST_BODY_PREVIEW_MAX_CHARS } from '../lib/api';
import { takeNotesCapturedIn, whyCapturedNoteIsNotListed } from '../lib/categoryCaptures';
import { noteAsListPreview } from '../lib/heldListViewStore';
import { creationSnapshotOf } from '../lib/newNoteCreationSnapshots';
import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';
import type { NoteDto } from '../types';

const JUST_CAPTURED_ROW_SELECTOR = '.cv-row--just-captured';

interface Options {
  category: string | null;
  /** The page was left for the editor and is shown again, rather than opened afresh. */
  returnedFromEditor: boolean;
  listedNotes: readonly NoteDto[];
  addToList: (note: NoteDto) => void;
}

interface CapturedNotesOnReturn {
  justCapturedNoteId: string | null;
  rowsRef: RefObject<HTMLUListElement | null>;
}

/** What a list may hold of a note read in full: a PIN-locked note's text stays out of it. */
function listItemFor(note: NoteDto): NoteDto {
  return noteAsListPreview(note.pin_locked ? { ...note, summary: '', body: '' } : note, LIST_BODY_PREVIEW_MAX_CHARS);
}

export function useCapturedNotesOnReturn({
  category, returnedFromEditor, listedNotes, addToList,
}: Options): CapturedNotesOnReturn {
  const [justCapturedNoteId, setJustCapturedNoteId] = useState<string | null>(null);
  const rowsRef = useRef<HTMLUListElement>(null);
  const addToListRef = useRef(addToList);
  addToListRef.current = addToList;

  const showCapturedNote = useCallback(async (noteId: string, capturedIn: string) => {
    // Never edited and not yet discarded: its discard is still running (the writer left through
    // the sidebar), so there is nothing to find.
    if (creationSnapshotOf(noteId) !== null) return;
    const note = await api.getNote(noteId);
    if (note.metadata.lifecycle?.marked_for_deletion_at) return;
    const explanation = whyCapturedNoteIsNotListed(note, capturedIn);
    if (explanation !== null) {
      showToast({
        kind: 'info',
        message: explanation,
        action: { label: 'Open note', onAction: () => useStore.getState().openEditor(noteId, 'edit') },
      });
      return;
    }
    if (useStore.getState().activeCategory !== capturedIn) return;
    addToListRef.current(listItemFor(note));
    setJustCapturedNoteId(noteId);
  }, []);

  useEffect(() => {
    if (!category) return;
    const capturedNoteIds = takeNotesCapturedIn(category);
    // Opened afresh: the writer has been elsewhere since, so the capture is old news.
    if (!returnedFromEditor) return;
    for (const noteId of capturedNoteIds) {
      // A failed read is not worth an error: the list's own refresh shows the note.
      showCapturedNote(noteId, category).catch(() => {});
    }
  }, [category, returnedFromEditor, showCapturedNote]);

  const justCapturedIsListed = justCapturedNoteId !== null && listedNotes.some((note) => note.id === justCapturedNoteId);
  useEffect(() => {
    if (!justCapturedIsListed) return;
    // A frame later: the held scroll position is put back in one of its own first.
    const frame = requestAnimationFrame(() => {
      const row = rowsRef.current?.querySelector(JUST_CAPTURED_ROW_SELECTOR);
      if (!row) return;
      row.scrollIntoView?.({ block: 'nearest' });
      // Back left the focus nowhere; the new row is where the writer is.
      if (document.activeElement === document.body) row.querySelector('button')?.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  }, [justCapturedIsListed, justCapturedNoteId]);

  return { justCapturedNoteId, rowsRef };
}
