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
  /** `uncheckedBacklinks`: links whose notes were not read yet, so any of them may be another own note. */
  | { status: 'loaded'; ownNotes: OwnNoteLinkingHere[]; uncheckedBacklinks: NoteBacklink[] }
  | { status: 'failed'; error: DescribedError };

/** Telling an own note from an excerpt reads the whole note, so a much-linked excerpt reads only
 * until it has this many own notes to show; "Show more" reads on. */
export const OWN_NOTES_SHOWN_PER_LOAD = 20;
const LINKING_NOTES_READ_AT_ONCE = 10;

/** Null when the note cannot be read now (gone since the backlinks were listed): it is left out. */
async function readLinkingNote(noteId: string): Promise<NoteDto | null> {
  try {
    return await api.getNote(noteId);
  } catch {
    return null;
  }
}

async function ownNotesAmong(backlinks: readonly NoteBacklink[]): Promise<OwnNoteLinkingHere[]> {
  const linkingNotes = await Promise.all(backlinks.map((backlink) => readLinkingNote(backlink.note_id)));
  return backlinks.flatMap((backlink, index) => {
    const linkingNote = linkingNotes[index];
    // Locked since the list was made: its title and text must not show.
    if (!linkingNote || linkingNote.pin_locked || noteSourceOf(linkingNote)) return [];
    return [{ ...backlink, untitled: isPlaceholderTitle(linkingNote.title) }];
  });
}

async function readNextOwnNotes(backlinks: NoteBacklink[]): Promise<Extract<OwnNotesLinkingHereLoad, { status: 'loaded' }>> {
  const ownNotes: OwnNoteLinkingHere[] = [];
  let readCount = 0;
  while (readCount < backlinks.length && ownNotes.length < OWN_NOTES_SHOWN_PER_LOAD) {
    ownNotes.push(...await ownNotesAmong(backlinks.slice(readCount, readCount + LINKING_NOTES_READ_AT_ONCE)));
    readCount += LINKING_NOTES_READ_AT_ONCE;
  }
  return { status: 'loaded', ownNotes, uncheckedBacklinks: backlinks.slice(readCount) };
}

/** `secondaryLoadQueue`: null until the excerpt's text is on screen. */
export function useOwnNotesLinkingHere(noteId: string, secondaryLoadQueue: SecondaryLoadQueue | null): {
  load: OwnNotesLinkingHereLoad; showMore: () => Promise<void>;
} {
  const [state, setState] = useState<{ forNoteId: string; load: OwnNotesLinkingHereLoad } | null>(null);
  useEffect(() => {
    if (!secondaryLoadQueue) return;
    let cancelled = false;
    const show = (load: OwnNotesLinkingHereLoad) => { if (!cancelled) setState({ forNoteId: noteId, load }); };
    const cancelQueuedLoad = secondaryLoadQueue.enqueue(SECONDARY_LOAD_PRIORITY.ownNotesOnExcerpt, () => api.noteBacklinks(noteId)
      .then(readNextOwnNotes)
      .then(show)
      .catch((error) => show({ status: 'failed', error: describeError(error) })));
    return () => {
      cancelled = true;
      cancelQueuedLoad();
    };
  }, [noteId, secondaryLoadQueue]);
  const load: OwnNotesLinkingHereLoad = state?.forNoteId === noteId ? state.load : { status: 'loading' };
  const showMore = async () => {
    if (load.status !== 'loaded') return;
    const more = await readNextOwnNotes(load.uncheckedBacklinks);
    // Only onto the list it continues: a second press, or another note since, drops it.
    setState((current) => (current?.load === load
      ? { forNoteId: noteId, load: { ...more, ownNotes: [...load.ownNotes, ...more.ownNotes] } }
      : current));
  };
  return { load, showMore };
}
