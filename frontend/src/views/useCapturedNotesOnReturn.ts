// Back on a category page after its "New in …": make sure the writer can find what they wrote.
// The held list predates the note and its refresh waits for idle time, so the stored note is read
// and added at once, its row is marked and scrolled to; a note the list will not show (category
// removed, hidden, archived) is explained in a toast instead.

import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';
import { api, LIST_BODY_PREVIEW_MAX_CHARS } from '../lib/api';
import { takeNotesCapturedIn, whyCapturedNoteIsNotListed } from '../lib/categoryCaptures';
import { noteDiscardIsInProgress, whenNoteDiscardSettles } from '../lib/discardUntouchedNewNote';
import { noteAsListPreview } from '../lib/heldListViewStore';
import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';
import type { NoteDto } from '../types';

const JUST_CAPTURED_ROW_SELECTOR = '.cv-row--just-captured';
const NO_NOTE_IDS: ReadonlySet<string> = new Set();

function openBookPath(): string | null {
  return useStore.getState().book?.path ?? null;
}

interface Options {
  category: string | null;
  /** The page was left for the editor and is shown again, rather than opened afresh. */
  returnedFromEditor: boolean;
  listedNotes: readonly NoteDto[];
  addToList: (note: NoteDto) => void;
  removeFromList: (noteId: string) => void;
}

interface CapturedNotesOnReturn {
  justCapturedNoteId: string | null;
  /** Notes to leave out of the list for now, though a read may still return them. */
  noteIdsBeingDiscarded: ReadonlySet<string>;
  rowsRef: RefObject<HTMLUListElement | null>;
}

/** What a list may hold of a note read in full: a PIN-locked note's text stays out of it. */
function listItemFor(note: NoteDto): NoteDto {
  return noteAsListPreview(note.pin_locked ? { ...note, summary: '', body: '' } : note, LIST_BODY_PREVIEW_MAX_CHARS);
}

export function useCapturedNotesOnReturn({
  category, returnedFromEditor, listedNotes, addToList, removeFromList,
}: Options): CapturedNotesOnReturn {
  const [justCapturedNoteId, setJustCapturedNoteId] = useState<string | null>(null);
  const rowsRef = useRef<HTMLUListElement>(null);
  const addToListRef = useRef(addToList);
  addToListRef.current = addToList;
  const removeFromListRef = useRef(removeFromList);
  removeFromListRef.current = removeFromList;

  // Never edited, left through the sidebar: the note is on its way to Trash while the list is
  // read, so its row is held back until that settles.
  const [noteIdsBeingDiscarded, setNoteIdsBeingDiscarded] = useState<ReadonlySet<string>>(NO_NOTE_IDS);

  const showCapturedNote = useCallback(async (noteId: string, capturedIn: string) => {
    const bookPath = openBookPath();
    await whenNoteDiscardSettles(noteId);
    if (openBookPath() !== bookPath) return;
    const note = await api.getNote(noteId);
    if (openBookPath() !== bookPath) return;
    if (note.metadata.lifecycle?.marked_for_deletion_at) {
      removeFromListRef.current(noteId);
      return;
    }
    const explanation = whyCapturedNoteIsNotListed(note, capturedIn);
    if (explanation !== null) {
      const { view, editingNoteId, openEditor } = useStore.getState();
      // Said on whatever page the writer has moved to, since it is their only notice; not when they
      // already have the note open.
      if (view === 'editor' && editingNoteId === noteId) return;
      showToast({
        kind: 'info',
        message: explanation,
        action: { label: 'Open note', onAction: () => openEditor(noteId, 'edit') },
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
    const beingDiscarded = capturedNoteIds.filter(noteDiscardIsInProgress);
    if (beingDiscarded.length > 0) setNoteIdsBeingDiscarded(new Set(beingDiscarded));
    // A failed read is not worth an error: the list's own refresh shows the note.
    void Promise.all(capturedNoteIds.map((noteId) => showCapturedNote(noteId, category).catch(() => {})))
      .then(() => { if (beingDiscarded.length > 0) setNoteIdsBeingDiscarded(NO_NOTE_IDS); });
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

  return { justCapturedNoteId, noteIdsBeingDiscarded, rowsRef };
}
