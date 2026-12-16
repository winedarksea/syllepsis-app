// Under the title of a note started with a category's "New in …": its categories, each removable
// without opening Details (which phones keep closed). Once the starting category is gone the line
// says where the note will be and offers to put it back. Saved with the note like any field edit.

import { useEffect, useRef, useState, type MouseEvent } from 'react';
import { CategoryCombobox } from '../components/CategoryCombobox';
import { HiddenByCategoryBadge } from '../components/HiddenByCategoryBadge';
import { Icon } from '../components/Icon';
import { categoriesStillHiding, describeWhereNoteIsListed } from '../lib/categoryCaptures';
import type { NoteDto } from '../types';
import './NewNoteCategoryLine.css';

const REMOVE_ICON_SIZE = 14;

interface Props {
  note: NoteDto;
  /** The category page the note was started from. */
  capturedInCategory: string;
  /** Existing category names to offer. */
  categoryNames: readonly string[];
  onChange: (next: NoteDto) => void;
}

/** A press must not take focus from the body: on a phone that would close the keyboard. */
function keepFocusWhereItIs(event: MouseEvent) {
  event.preventDefault();
}

export function NewNoteCategoryLine({ note, capturedInCategory, categoryNames, onChange }: Props) {
  const [addingCategory, setAddingCategory] = useState(false);
  const lineRef = useRef<HTMLDivElement>(null);
  const stillInCategory = note.categories.includes(capturedInCategory);

  // A keyboard press removes the button it was made on; its counterpart takes the focus.
  const categoryCountRef = useRef(note.categories.length);
  useEffect(() => {
    if (categoryCountRef.current === note.categories.length) return;
    categoryCountRef.current = note.categories.length;
    if (document.activeElement === document.body) lineRef.current?.querySelector('button')?.focus({ preventScroll: true });
  }, [note.categories.length]);

  return (
    <div ref={lineRef} className="new-note-categories" role="group" aria-label="Note categories">
      {note.categories.map((category) => (
        <span key={category} className="new-note-categories__chip">
          <span className="new-note-categories__name">#{category}</span>
          <button
            type="button"
            className="btn btn--ghost btn--sm btn--icon"
            aria-label={`Remove #${category} from this note`}
            title={`Remove #${category}`}
            onMouseDown={keepFocusWhereItIs}
            onClick={() => onChange({ ...note, categories: note.categories.filter((name) => name !== category) })}
          >
            <Icon name="close" size={REMOVE_ICON_SIZE} />
          </button>
        </span>
      ))}
      <HiddenByCategoryBadge note={{ hidden_by_categories: categoriesStillHiding(note) }} />
      {/* Always mounted: a live region added together with its text may not be announced. */}
      <span className="new-note-categories__destination" role="status">
        {stillInCategory ? '' : `Not in #${capturedInCategory}. This note will be in ${describeWhereNoteIsListed(note)}.`}
      </span>
      {!stillInCategory && (
        <button
          type="button"
          className="btn btn--ghost btn--sm"
          aria-label={`Add back #${capturedInCategory}`}
          onMouseDown={keepFocusWhereItIs}
          onClick={() => onChange({ ...note, categories: [...note.categories, capturedInCategory] })}
        >
          Add back
        </button>
      )}
      {addingCategory ? (
        <CategoryCombobox
          className="new-note-categories__add"
          categories={categoryNames}
          excluded={note.categories}
          ariaLabel="Add a category to this note"
          placeholder="Add category"
          onChoose={(name) => {
            setAddingCategory(false);
            onChange({ ...note, categories: [...note.categories, name] });
          }}
        />
      ) : (
        <button type="button" className="btn btn--ghost btn--sm new-note-categories__add" onClick={() => setAddingCategory(true)}>
          + Category
        </button>
      )}
    </div>
  );
}
