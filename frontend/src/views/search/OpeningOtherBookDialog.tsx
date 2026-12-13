// Modal shown while an other-books hit's book opens (useOpenInOtherBook.ts). Opening a large book
// takes seconds on a phone; the modal keeps this book's workspace inert meanwhile, so nothing can be
// opened or edited here after the backend has already swapped to the other book.

import { Dialog } from '../../components/Dialog';
import type { CrossBookNote } from '../../types';

export function OpeningOtherBookDialog({ openingHit }: { openingHit: CrossBookNote | null }) {
  return (
    <Dialog
      open={openingHit !== null}
      onClose={() => undefined}
      dismissible={false}
      size="sm"
      title={openingHit ? `Opening ${openingHit.book_name}…` : undefined}
    >
      <p role="status">The note opens once the book is ready.</p>
    </Dialog>
  );
}
