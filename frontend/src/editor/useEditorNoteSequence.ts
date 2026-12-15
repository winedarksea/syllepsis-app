// The editor header's Previous/Next. While the note was opened from a Notebox row (and the writer
// has not opened a note any other way since) they walk that list, in its order, in the default
// mode (as the rows open); otherwise they walk the book in Read mode. Also feeds "Place and next".

import { useCallback, useMemo } from 'react';
import { api } from '../lib/api';
import {
  activeSequenceFor, markNoteLeftSequence, moveSequenceTo, sequenceNeighborsOf, useEditorNoteSequenceStore,
  type EditorNoteSequenceEntry,
} from '../lib/editorNoteSequenceStore';
import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';
import type { PlaceInBookOutcome, PlacementSequenceControl } from '../placement';
import { neighborsInBookOrder } from '../lib/bookOrderStore';
import type { NoteNeighborSummary, NoteNeighbors } from '../types';
import { displayNeighbor } from './EditorChrome';

type Direction = 'previous' | 'next';

export interface EditorNoteSequenceOptions {
  noteId: string;
  /** The cached book order, walked when no list sequence is active. */
  bookOrder: NoteNeighborSummary[] | null;
  /** Saves the note (and settles its untouched-new-note cleanup) before another note opens;
   * false keeps the writer on this note. */
  leaveCurrentNote: () => Promise<boolean>;
}

export interface EditorNoteNavigation {
  hasPrevious: boolean;
  previousTitle: string;
  onPrevious: () => void;
  hasNext: boolean;
  nextTitle: string;
  onNext: () => void;
  /** Set while a list sequence is active. */
  placementSequence: PlacementSequenceControl | undefined;
}

function editorStillShows(noteId: string): boolean {
  const { editingNoteId, view } = useStore.getState();
  return view === 'editor' && editingNoteId === noteId;
}

function couldNotOpenMessage(entry: EditorNoteSequenceEntry, originLabel: string): string {
  return `Skipped "${entry.title}" in ${originLabel}: it could not be opened.`;
}

const NO_BOOK_NEIGHBORS: NoteNeighbors = { previous: null, next: null };

export function useEditorNoteSequence({ noteId, bookOrder, leaveCurrentNote }: EditorNoteSequenceOptions): EditorNoteNavigation {
  const openEditor = useStore((state) => state.openEditor);
  const sequence = useEditorNoteSequenceStore((state) => (state.sequence?.currentNoteId === noteId ? state.sequence : null));
  const bookNeighbors = useMemo(() => (bookOrder ? neighborsInBookOrder(bookOrder, noteId) : null), [bookOrder, noteId]);
  const sequenceNeighbors = useMemo(() => (sequence ? sequenceNeighborsOf(sequence, noteId) : null), [sequence, noteId]);

  const openBookNeighbor = useCallback(async (neighborNoteId: string) => {
    if (!(await leaveCurrentNote())) return;
    openEditor(neighborNoteId, 'read', { keepReadingTrail: true });
  }, [leaveCurrentNote, openEditor]);

  // Each candidate is read first: one that cannot be read is skipped (and the writer told), one
  // that has left the list since it was recorded is skipped quietly.
  const openInSequence = useCallback(async (direction: Direction) => {
    if (!(await leaveCurrentNote())) return;
    let candidate = (() => {
      const active = activeSequenceFor(noteId);
      return active ? sequenceNeighborsOf(active, noteId)[direction] : null;
    })();
    while (candidate) {
      const active = activeSequenceFor(noteId);
      if (!active || !editorStillShows(noteId)) return;
      let candidateIsListed: boolean;
      try {
        const candidateNote = await api.getNote(candidate.noteId);
        // In Trash (e.g. a discarded empty note) or, where placing leaves the list, in the book.
        candidateIsListed = !candidateNote.metadata.lifecycle?.marked_for_deletion_at
          && !(active.placedNotesLeaveList && candidateNote.sorted);
      } catch {
        showToast({ kind: 'info', message: couldNotOpenMessage(candidate, active.originLabel) });
        candidateIsListed = false;
      }
      // The writer went elsewhere while the note was read.
      if (!activeSequenceFor(noteId) || !editorStillShows(noteId)) return;
      if (candidateIsListed) {
        moveSequenceTo(candidate.noteId);
        openEditor(candidate.noteId, undefined, { keepReadingTrail: true });
        return;
      }
      markNoteLeftSequence(candidate.noteId);
      const updated = activeSequenceFor(noteId);
      candidate = updated ? sequenceNeighborsOf(updated, candidate.noteId)[direction] : null;
    }
  }, [leaveCurrentNote, noteId, openEditor]);

  const placementSequence = useMemo<PlacementSequenceControl | undefined>(() => {
    if (!sequence) return undefined;
    return {
      offerPlaceAndNext: Boolean(sequenceNeighbors?.next),
      onPlacementSettled: (outcome: PlaceInBookOutcome) => {
        if (outcome.kind !== 'placed') return;
        const active = activeSequenceFor(noteId);
        if (!active) return;
        if (active.placedNotesLeaveList && outcome.result.note.sorted) markNoteLeftSequence(noteId);
        if (outcome.andNext) void openInSequence('next');
      },
    };
  }, [noteId, openInSequence, sequence, sequenceNeighbors]);

  if (sequence && sequenceNeighbors) {
    const { previous, next } = sequenceNeighbors;
    const label = sequence.originLabel;
    return {
      hasPrevious: previous !== null,
      previousTitle: previous ? `Previous in ${label}: ${previous.title}` : `No previous note in ${label}`,
      onPrevious: () => { if (previous) void openInSequence('previous'); },
      hasNext: next !== null,
      nextTitle: next ? `Next in ${label}: ${next.title}` : `No next note in ${label}`,
      onNext: () => { if (next) void openInSequence('next'); },
      placementSequence,
    };
  }
  const { previous, next } = bookNeighbors ?? NO_BOOK_NEIGHBORS;
  return {
    hasPrevious: previous !== null,
    previousTitle: previous ? `Previous: ${displayNeighbor(previous)}` : 'No previous note in book',
    onPrevious: () => { if (previous) void openBookNeighbor(previous.id); },
    hasNext: next !== null,
    nextTitle: next ? `Next: ${displayNeighbor(next)}` : 'No next note in book',
    onNext: () => { if (next) void openBookNeighbor(next.id); },
    placementSequence: undefined,
  };
}
