// One "Other books" search hit: the note's title, its book, the text around the match, and
// "Open in that book", which switches books (see lib/openNoteInOtherBook.ts). The row body is not
// a button: opening switches the whole workspace, so it is one deliberate, labelled action.

import { displayTitle, markdownToPlainPreview } from '../../lib/utils';
import type { CrossBookNote } from '../../types';

interface CrossBookHitRowProps {
  hit: CrossBookNote;
  /** True while any other-book open is running: one switch at a time. */
  openDisabled: boolean;
  onOpenInBook: (hit: CrossBookNote) => void;
}

export function CrossBookHitRow({ hit, openDisabled, onOpenInBook }: CrossBookHitRowProps) {
  const title = displayTitle(hit.title, hit.summary);
  // The excerpt shows why the note matched, so it leads; the summary covers an empty body.
  const preview = [hit.excerpt, hit.summary]
    .map(markdownToPlainPreview)
    .find((text) => text && text !== title);
  return (
    <li className="list-row sv-hit-cross-book">
      <div className="sv-cross-book-body">
        <span className="list-row__heading">
          <span className="list-row__title">{title}</span>
          <span className="sv-cross-book-badge">{hit.book_name}</span>
        </span>
        {preview && <span className="list-row__preview">{preview}</span>}
      </div>
      <div className="list-row__action-strip">
        <button
          type="button"
          className="btn btn--sm btn--ghost"
          disabled={openDisabled}
          aria-label={`Open “${title}” in ${hit.book_name}`}
          onClick={() => onOpenInBook(hit)}
        >
          Open in that book
        </button>
      </div>
    </li>
  );
}
