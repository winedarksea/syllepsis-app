// Takes over a note the server returned without undoing fields the writer changed since. The
// server's copy describes the note as it was sent: adopting it whole reverted a category removed
// during an autosave, on screen and then on disk through the trailing save.
//
// Three-way, per field: a field that differs from `base` was edited here and is kept; every other
// one follows the server, which owns timestamps, lock state, place in the book and the fields it
// computes. Title, summary and body are not merged here: the editor holds them in their own state.

import type { NoteDto } from '../types';

type PlainObject = Record<string, unknown>;

function isPlainObject(value: unknown): value is PlainObject {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Unset fields arrive as null or not at all, and are cleared here as undefined: all the same. */
function sameValue(left: unknown, right: unknown): boolean {
  if (left == null || right == null) return left == null && right == null;
  if (Array.isArray(left) && Array.isArray(right)) {
    return left.length === right.length && left.every((item, index) => sameValue(item, right[index]));
  }
  if (isPlainObject(left) && isPlainObject(right)) {
    return [...new Set([...Object.keys(left), ...Object.keys(right)])].every((key) => sameValue(left[key], right[key]));
  }
  return left === right;
}

function mergedField(base: unknown, local: unknown, saved: unknown): unknown {
  if (sameValue(local, base)) return saved;
  if (!isPlainObject(base) || !isPlainObject(local) || !isPlainObject(saved)) return local;
  const merged: PlainObject = { ...saved };
  for (const key of new Set([...Object.keys(base), ...Object.keys(local)])) {
    if (!sameValue(local[key], base[key])) merged[key] = mergedField(base[key], local[key], saved[key]);
  }
  return merged;
}

/** By name, not as one value: the server adds categories from `#tags` in the body it was sent. */
function mergedCategories(base: string[], local: string[], saved: string[]): string[] {
  const kept = saved.filter((name) => local.includes(name) || !base.includes(name));
  return [...kept, ...local.filter((name) => !base.includes(name) && !kept.includes(name))];
}

/** `saved` with the fields edited in `local` since `base` (the note sent, or last on disk). */
export function savedNoteKeepingLocalEdits(base: NoteDto, local: NoteDto, saved: NoteDto): NoteDto {
  if (local === base) return saved;
  return {
    ...saved,
    categories: mergedCategories(base.categories, local.categories, saved.categories),
    location: mergedField(base.location, local.location, saved.location) as NoteDto['location'],
    metadata: mergedField(base.metadata, local.metadata, saved.metadata) as NoteDto['metadata'],
  };
}
