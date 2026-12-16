// "Collected this session · 3" (the list is gone once the book closes): opens the collected notes panel. Shown only while something is collected, in
// Search, beside Related notes and in the Graph's panel.

import { openCollectedNotesPanel, useCollectedNotesStore } from './collectedNotesStore';
import './CollectedNotes.css';

export function CollectedNotesButton() {
  const count = useCollectedNotesStore((state) => state.entries.length);
  if (count === 0) return null;
  return (
    <button type="button" className="btn btn--sm collected-notes-button" aria-haspopup="dialog" onClick={openCollectedNotesPanel}>
      Collected this session · {count}
    </button>
  );
}

/** The button on a bar of its own, where no Related notes bar holds it. Nothing while the list is empty. */
export function CollectedNotesBar({ hidden = false }: { hidden?: boolean }) {
  const isEmpty = useCollectedNotesStore((state) => state.entries.length === 0);
  if (isEmpty) return null;
  return <div className="collected-notes-bar" hidden={hidden}><CollectedNotesButton /></div>;
}
