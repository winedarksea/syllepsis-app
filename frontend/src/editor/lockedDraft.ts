// Local drafts for lifecycle-locked notes: body edits are never autosaved to a locked note, so
// they are kept in localStorage until submitted as a proposal or discarded. The key includes a
// hash of the stored body so a draft written against an older body is not restored over a newer one.

import type { NoteDto } from '../types';

const LOCKED_NOTE_DRAFT_PREFIX = 'syllepsis.lockedDraft';

function editorStorage(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

function stableTextHash(text: string): string {
  let hash = 2166136261;
  for (let index = 0; index < text.length; index++) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(16);
}

function lockedDraftKey(note: NoteDto): string {
  return `${LOCKED_NOTE_DRAFT_PREFIX}.${note.id}.${stableTextHash(note.body)}`;
}

export function readLockedDraft(note: NoteDto): string | null {
  return editorStorage()?.getItem(lockedDraftKey(note)) ?? null;
}

export function writeLockedDraft(note: NoteDto, draftBody: string) {
  editorStorage()?.setItem(lockedDraftKey(note), draftBody);
}

export function removeLockedDraft(note: NoteDto) {
  editorStorage()?.removeItem(lockedDraftKey(note));
}

export function hasLifecycleLock(note: NoteDto | null | undefined): boolean {
  const lock = note?.metadata.lifecycle?.lock;
  return !!lock && lock !== 'none';
}

/** Notes core refuses to merge or split: PIN-locked summaries/bodies are ciphertext, and a
 *  lifecycle lock (unlock delay, fact-check gate) only lets the body change through a proposal. */
export function isMergeableNote(note: NoteDto): boolean {
  return !note.pin_locked && !hasLifecycleLock(note);
}
