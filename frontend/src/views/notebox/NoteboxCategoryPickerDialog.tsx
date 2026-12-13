// Picks the category for a Notebox action on one or more notes. "Add category" takes any valid
// name (known ones are suggested); "Place under heading" picks one of the book's headings. Only
// categories the backend will accept are offered: hidden ones, and ones that hide or exclude their
// notes, would change the notes' privacy as a side effect, so core refuses them.

import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from 'react';
import { Dialog } from '../../components/Dialog';
import { registerAndroidBackDismissal } from '../../lib/androidBackDismissal';
import type { CategoryListing } from '../../types';
import { categoriesNoteboxMayAssign, categoryNameProblem } from './noteboxCategoryChoices';
import './NoteboxSelection.css';

export type NoteboxCategoryPurpose = 'add-category' | 'place-under-heading';

const PURPOSE_TEXT: Record<NoteboxCategoryPurpose, { title: string; field: string; confirm: string }> = {
  'add-category': { title: 'Add category', field: 'Category', confirm: 'Add category' },
  'place-under-heading': { title: 'Place under heading', field: 'Heading', confirm: 'Place in book' },
};

interface NoteboxCategoryPickerDialogProps {
  purpose: NoteboxCategoryPurpose;
  noteCount: number;
  categories: readonly CategoryListing[];
  onChoose: (category: CategoryListing | { name: string; long_name: string }) => void;
  onDismiss: () => void;
}

export function NoteboxCategoryPickerDialog({
  purpose, noteCount, categories, onChoose, onDismiss,
}: NoteboxCategoryPickerDialogProps) {
  const text = PURPOSE_TEXT[purpose];
  const offered = useMemo(() => categoriesNoteboxMayAssign(categories), [categories]);
  const [typedName, setTypedName] = useState('');
  const [chosenHeading, setChosenHeading] = useState(offered[0]?.name ?? '');
  const [showProblem, setShowProblem] = useState(false);
  const fieldRef = useRef<HTMLInputElement & HTMLSelectElement>(null);
  const datalistId = useId();
  const problemId = useId();

  useEffect(() => registerAndroidBackDismissal(onDismiss), [onDismiss]);

  const trimmedName = typedName.trim().replace(/^#/, '');
  const problem = purpose === 'add-category'
    ? categoryNameProblem(trimmedName, categories)
    : (chosenHeading ? null : 'This book has no headings to place under yet');

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (problem) {
      setShowProblem(true);
      return;
    }
    if (purpose === 'add-category') {
      onChoose(offered.find((category) => category.name === trimmedName) ?? { name: trimmedName, long_name: trimmedName });
    } else {
      const heading = offered.find((category) => category.name === chosenHeading);
      if (heading) onChoose(heading);
    }
  };

  const notesText = noteCount === 1 ? '1 note' : `${noteCount} notes`;
  return (
    <Dialog
      open
      onClose={onDismiss}
      title={`${text.title} · ${notesText}`}
      size="sm"
      className="notebox-picker"
      onSubmit={submit}
      initialFocusRef={fieldRef}
      closeOnBackdropClick={false}
      actions={(
        <>
          <button type="button" className="btn btn--ghost" onClick={onDismiss}>Cancel</button>
          <button type="submit" className="btn btn--primary" disabled={purpose === 'place-under-heading' && !!problem}>
            {text.confirm}
          </button>
        </>
      )}
    >
      <label className="notebox-options-field">
        {text.field}
        {purpose === 'add-category' ? (
          <>
            <input
              ref={fieldRef}
              type="text"
              value={typedName}
              list={datalistId}
              autoComplete="off"
              aria-invalid={showProblem && !!problem}
              aria-describedby={showProblem && problem ? problemId : undefined}
              onChange={(event) => setTypedName(event.target.value)}
            />
          </>
        ) : (
          <select ref={fieldRef} value={chosenHeading} onChange={(event) => setChosenHeading(event.target.value)}>
            {offered.map((category) => <option key={category.name} value={category.name}>{category.long_name}</option>)}
          </select>
        )}
      </label>
      {purpose === 'add-category' && (
        <datalist id={datalistId}>
          {offered.map((category) => <option key={category.name} value={category.name}>{category.long_name}</option>)}
        </datalist>
      )}
      {(showProblem || purpose === 'place-under-heading') && problem && (
        <p className="notebox-picker-problem" id={problemId} role="alert">{problem}</p>
      )}
    </Dialog>
  );
}
