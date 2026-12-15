// The writer's own notes that link to the open excerpt. Core's backlinks decide what may show at all
// (hidden, archived, trashed and PIN-locked notes never do) but do not say who wrote each note, so
// every linking note is read once, behind the body like the editor's other secondary loads.

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import { describeError, type DescribedError } from '../lib/describeError';
import { noteSourceOf } from '../lib/noteSource';
import { isPlaceholderTitle } from '../lib/utils';
import type { NoteBacklink, NoteDto } from '../types';
import { SECONDARY_LOAD_PRIORITY, type SecondaryLoadQueue } from './useDeferredNoteSecondaryLoads';

export interface OwnNoteLinkingHere extends NoteBacklink {
  /** An untitled note's label is its own first line, which the excerpt already shows. */
  untitled: boolean;
}

export type OwnNotesLinkingHereLoad =
  | { status: 'loading' }
  | { status: 'loaded'; ownNotes: OwnNoteLinkingHere[] }
  | { status: 'failed'; error: DescribedError };

/** Null when the note cannot be read now (gone since the backlinks were listed): it is left out. */
async function readLinkingNote(noteId: string): Promise<NoteDto | null> {
  try {
    return await api.getNote(noteId);
  } catch {
    return null;
  }
}

async function readOwnNotesLinkingTo(noteId: string): Promise<OwnNoteLinkingHere[]> {
  const backlinks = await api.noteBacklinks(noteId);
  const linkingNotes = await Promise.all(backlinks.map((backlink) => readLinkingNote(backlink.note_id)));
  return backlinks.flatMap((backlink, index) => {
    const linkingNote = linkingNotes[index];
    // Locked since the list was made: its title and text must not show.
    if (!linkingNote || linkingNote.pin_locked || noteSourceOf(linkingNote)) return [];
    return [{ ...backlink, untitled: isPlaceholderTitle(linkingNote.title) }];
  });
}

/** `secondaryLoadQueue`: null until the excerpt's text is on screen. */
export function useOwnNotesLinkingHere(noteId: string, secondaryLoadQueue: SecondaryLoadQueue | null): OwnNotesLinkingHereLoad {
  const [state, setState] = useState<{ forNoteId: string; load: OwnNotesLinkingHereLoad } | null>(null);
  useEffect(() => {
    if (!secondaryLoadQueue) return;
    let cancelled = false;
    const show = (load: OwnNotesLinkingHereLoad) => { if (!cancelled) setState({ forNoteId: noteId, load }); };
    const cancelQueuedLoad = secondaryLoadQueue.enqueue(SECONDARY_LOAD_PRIORITY.ownNotesOnExcerpt, () => readOwnNotesLinkingTo(noteId)
      .then((ownNotes) => show({ status: 'loaded', ownNotes }))
      .catch((error) => show({ status: 'failed', error: describeError(error) })));
    return () => {
      cancelled = true;
      cancelQueuedLoad();
    };
  }, [noteId, secondaryLoadQueue]);
  return state?.forNoteId === noteId ? state.load : { status: 'loading' };
}
