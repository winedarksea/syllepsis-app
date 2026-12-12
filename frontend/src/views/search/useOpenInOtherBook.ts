// "Open in that book" for an other-books hit: tracks the hit whose book is opening, so the list
// can disable its buttons and OpeningOtherBookDialog can hold the workspace meanwhile.

import { useCallback, useRef, useState } from 'react';
import { openNoteInOtherBook } from '../../lib/openNoteInOtherBook';
import type { CrossBookNote } from '../../types';

export interface OpenInOtherBook {
  /** The hit whose book is opening, or null when idle. */
  openingHit: CrossBookNote | null;
  openInBook: (hit: CrossBookNote) => void;
}

export function useOpenInOtherBook(): OpenInOtherBook {
  const [openingHit, setOpeningHit] = useState<CrossBookNote | null>(null);
  // State lags a render behind; two calls in one tick must not let the second (rejected by
  // openNoteInOtherBook's guard) clear the first's modal while its backend swap is running.
  const openInFlightRef = useRef(false);
  const openInBook = useCallback((hit: CrossBookNote) => {
    if (openInFlightRef.current) return;
    openInFlightRef.current = true;
    setOpeningHit(hit);
    void openNoteInOtherBook({ bookPath: hit.book_path, bookName: hit.book_name, noteId: hit.note_id })
      .then((opened) => {
        // On success the workspace remounts for the other book; only a failure returns here.
        if (opened) return;
        openInFlightRef.current = false;
        setOpeningHit(null);
      });
  }, []);
  return { openingHit, openInBook };
}
