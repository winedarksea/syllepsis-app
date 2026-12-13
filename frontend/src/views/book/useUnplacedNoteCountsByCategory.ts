// Per-category count of notes waiting for a place in the book (the Notebox's To place), for
// Arrange's "n unplaced notes tagged #x" links. A failed read only hides the links. Counted again
// whenever Book View's items are re-read (after a move, Move… or Undo), so they stay current.

import { useEffect, useState } from 'react';
import { api } from '../../lib/api';
import type { RenderItem } from '../../types';
import { noteAwaitsPlacement } from '../noteboxNoteState';
import { countUnplacedNotesByCategory } from './bookArrangeModel';

const NO_COUNTS: ReadonlyMap<string, number> = new Map();

export function useUnplacedNoteCountsByCategory(bookViewItems: readonly RenderItem[]): ReadonlyMap<string, number> {
  const [counts, setCounts] = useState<ReadonlyMap<string, number>>(NO_COUNTS);
  useEffect(() => {
    let cancelled = false;
    api.listNotePreviews('active')
      .then((notes) => {
        if (!cancelled) setCounts(countUnplacedNotesByCategory(notes.filter(noteAwaitsPlacement)));
      })
      .catch((error: unknown) => {
        // Only the shortcut links depend on this; Arrange itself works without them.
        console.warn('Unplaced note counts unavailable', error);
      });
    return () => { cancelled = true; };
  }, [bookViewItems]);
  return counts;
}
