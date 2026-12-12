// What each note created in this session looked like when it was created, so leaving a note the
// writer never touched can move it to Trash (see discardUntouchedNewNote). Memory only: after a
// restart nothing is cleaned.
//
// A snapshot is dropped for good (the note is kept) as soon as anything could have written to the
// note: any editor save of it, even one that wrote the same text back. Being empty is never enough.

import type { NoteDto, ObjectType } from '../types';
import { useStore } from './store';

export interface NewNoteCreationSnapshot {
  bookPath: string | null;
  note: NoteDto;
}

/** Types whose whole content is title, summary and body. A table's cells live in a separate CSV
 * (save_table_data) and drawings/pictures in assets, so those are never judged untouched. */
const TYPES_WHOLLY_IN_TITLE_SUMMARY_AND_BODY: ReadonlySet<ObjectType> = new Set<ObjectType>(['note']);

const snapshotsByNoteId = new Map<string, NewNoteCreationSnapshot>();
let unsubscribeFromSaves: (() => void) | null = null;

/** Called with the note `create_note` returned, before the editor opens it. */
export function recordNewNoteCreationSnapshot(createdNote: NoteDto) {
  if (!TYPES_WHOLLY_IN_TITLE_SUMMARY_AND_BODY.has(createdNote.type)) return;
  ensureSavesDropSnapshots();
  snapshotsByNoteId.set(createdNote.id, { bookPath: useStore.getState().book?.path ?? null, note: createdNote });
}

export function creationSnapshotOf(noteId: string): NewNoteCreationSnapshot | null {
  const snapshot = snapshotsByNoteId.get(noteId);
  if (!snapshot) return null;
  // A snapshot from another book says nothing about a note with the same id here.
  return snapshot.bookPath === (useStore.getState().book?.path ?? null) ? snapshot : null;
}

/** The note is kept from now on (saved, discarded, or the check could not prove it untouched). */
export function forgetCreationSnapshot(noteId: string) {
  snapshotsByNoteId.delete(noteId);
}

/** Test isolation only. */
export function forgetAllCreationSnapshots() {
  snapshotsByNoteId.clear();
}

function ensureSavesDropSnapshots() {
  if (unsubscribeFromSaves) return;
  // The editor bumps `noteSavedRevision` after every successful save of a note.
  unsubscribeFromSaves = useStore.subscribe((state, previous) => {
    if (state.noteSavedRevision === previous.noteSavedRevision || !state.lastSavedNoteId) return;
    snapshotsByNoteId.delete(state.lastSavedNoteId);
  });
}

function bodyForComparison(body: string): string {
  // Core drops one trailing newline when it reads a file back.
  return body.replace(/\r\n/g, '\n').replace(/\n$/, '');
}

function sameStrings(left: readonly string[], right: readonly string[]): boolean {
  return left.length === right.length && left.every((value, index) => value === right[index]);
}

function sameInstant(left: string, right: string): boolean {
  const leftMilliseconds = Date.parse(left);
  return !Number.isNaN(leftMilliseconds) && leftMilliseconds === Date.parse(right);
}

/** True only when the stored note is provably the note as created: same text, categories, no
 * place in the book, never updated since, and nothing attached, locked or derived from it. Any
 * doubt answers false (keep the note). */
export function storedNoteIsUntouchedSinceCreation(stored: NoteDto, created: NoteDto): boolean {
  return stored.id === created.id
    && TYPES_WHOLLY_IN_TITLE_SUMMARY_AND_BODY.has(created.type)
    && stored.type === created.type
    && stored.title === created.title
    && stored.summary === created.summary
    && bodyForComparison(stored.body) === bodyForComparison(created.body)
    && sameStrings(stored.categories, created.categories)
    && !stored.prior && !created.prior && !stored.sorted
    && !stored.location
    && !stored.asset && !created.asset
    && !stored.commentary
    && !stored.pin_locked
    && !stored.body_is_preview
    && (stored.metadata.lifecycle?.lock ?? 'none') === 'none'
    && !stored.metadata.lifecycle?.marked_for_deletion_at
    && (stored.metadata.locked_asset_refs?.length ?? 0) === 0
    && sameInstant(stored.metadata.dates.updated, created.metadata.dates.updated);
}
