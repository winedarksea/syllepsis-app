// "Open in that book" for an other-books hit: tracks the hit whose book is opening, so the list
// can disable its buttons and OpeningOtherBookDialog can hold the workspace meanwhile.

import { useCallback, useState } from 'react';
import { openNoteInOtherBook } from '../../lib/openNoteInOtherBook';
import type { CrossBookNote } from '../../types';

export interface OpenInOtherBook {
  /** The hit whose book is opening, or null when idle. */
  openingHit: CrossBookNote | null;
  openInBook: (hit: CrossBookNote) => void;
}

export function useOpenInOtherBook(): OpenInOtherBook {
  const [openingHit, setOpeningHit] = useState<CrossBookNote | null>(null);
  const openInBook = useCallback((hit: CrossBookNote) => {
    setOpeningHit(hit);
    void openNoteInOtherBook({ bookPath: hit.book_path, bookName: hit.book_name, noteId: hit.note_id })
      .then((opened) => {
        // On success the workspace remounts for the other book; only a failure returns here.
        if (!opened) setOpeningHit(null);
      });
  }, []);
  return { openingHit, openInBook };
}
