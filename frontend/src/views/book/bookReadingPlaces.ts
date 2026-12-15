// Names for places in the book that survive an edit. A pixel offset or a block index shifts when a
// note is added or moved above the reader; a heading or a note keeps its name.

import { ulidTail } from '../../lib/noteLinks';
import type { BookBlock } from './bookBlocks';

export interface BookPlace {
  /** The heading's id, or the note's ulid: renaming a note changes the rest of its id. */
  placeKey: string;
  blockIndex: number;
  /** Set for a note that starts part-way down its block (same paragraph as the one before). */
  noteIdWithinBlock: string | null;
}

/** Every heading and note in reading order, with a lookup by name. */
export interface BookPlaces {
  inReadingOrder: BookPlace[];
  byKey: ReadonlyMap<string, BookPlace>;
}

export function placeKeyOfNote(noteId: string): string {
  return `note:${ulidTail(noteId)}`;
}

export function listBookPlaces(blocks: readonly BookBlock[]): BookPlaces {
  const inReadingOrder = blocks.flatMap((block, blockIndex): BookPlace[] => (
    block.kind === 'heading'
      ? [{ placeKey: `heading:${block.headingId}`, blockIndex, noteIdWithinBlock: null }]
      : block.notes.map((note, noteIndex) => ({
        placeKey: placeKeyOfNote(note.id), blockIndex, noteIdWithinBlock: noteIndex === 0 ? null : note.id,
      }))
  ));
  return { inReadingOrder, byKey: new Map(inReadingOrder.map((place) => [place.placeKey, place])) };
}

/** Where the reader is: a place, and how far past its start. Negative above the first block,
 *  where the page header still shows. */
export interface BookReadingAnchor {
  placeKey: string;
  offsetPx: number;
}

/** The anchor for the changed book: itself while its place is still there, else the start of the
 *  nearest place that is. What followed a removed note wins a tie: it has moved up into the gap. */
export function anchorInChangedBook(
  anchor: BookReadingAnchor, before: BookPlaces, after: BookPlaces,
): BookReadingAnchor | null {
  if (after.byKey.has(anchor.placeKey)) return anchor;
  const oldPosition = before.inReadingOrder.findIndex((place) => place.placeKey === anchor.placeKey);
  if (oldPosition === -1) return null;
  for (let distance = 1; distance < before.inReadingOrder.length; distance++) {
    for (const position of [oldPosition + distance, oldPosition - distance]) {
      const candidate = before.inReadingOrder[position];
      if (candidate && after.byKey.has(candidate.placeKey)) return { placeKey: candidate.placeKey, offsetPx: 0 };
    }
  }
  return null;
}
