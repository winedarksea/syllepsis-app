// Settings → Book: the book's cover emoji, shown beside the title in the Book View and used as the
// published site's favicon. Mirrors the category icon editor: a short input with a live preview.

import { useEffect, useState } from 'react';
import { loadBookCover, saveBookCover } from '../../lib/bookCoverStore';
import { Field } from './SettingsFields';

/** UTF-16 units: the backend's 64-byte cap is at most 32 units (room for a skin-toned ZWJ
 * family). The backend's one-grapheme rule is the real check. */
const BOOK_COVER_INPUT_MAX_LENGTH = 32;

interface BookCoverPanelProps {
  bookId: string;
  onNotice: (message: string) => void;
  onError: (message: string) => void;
}

export function BookCoverPanel({ bookId, onNotice, onError }: BookCoverPanelProps) {
  const [savedCover, setSavedCover] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let cancelled = false;
    loadBookCover(bookId)
      .then((cover) => {
        if (cancelled) return;
        setSavedCover(cover);
        setDraft(cover ?? '');
      })
      .catch((e) => { if (!cancelled) onError(String(e)); });
    return () => { cancelled = true; };
  }, [bookId, onError]);

  const trimmedDraft = draft.trim();
  const dirty = trimmedDraft !== (savedCover ?? '');

  async function save(cover: string | null) {
    setSaving(true);
    try {
      const saved = await saveBookCover(bookId, cover);
      setSavedCover(saved);
      setDraft(saved ?? '');
      onNotice(saved ? 'Book cover saved.' : 'Book cover cleared.');
    } catch (e) {
      onError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <>
      <Field label="Cover emoji" hint="Shown beside the book title and as the published site’s icon.">
        <input
          className="sv-input"
          aria-label="Cover emoji"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          placeholder="📚"
          maxLength={BOOK_COVER_INPUT_MAX_LENGTH}
        />
        {trimmedDraft && (
          <span className="sv-book-cover-preview" data-testid="book-cover-preview" aria-hidden="true">
            {trimmedDraft}
          </span>
        )}
      </Field>
      <div className="sv-savebar">
        <button className="btn" disabled={saving || savedCover === null} onClick={() => save(null)}>
          Clear
        </button>
        <button
          className="btn btn--primary"
          disabled={saving || !dirty}
          onClick={() => save(trimmedDraft || null)}
        >
          {saving ? 'Saving…' : 'Save'}
        </button>
      </div>
    </>
  );
}
