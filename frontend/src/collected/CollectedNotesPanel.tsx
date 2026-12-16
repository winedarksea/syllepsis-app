// The collected notes panel: compare what was collected, take out a weak match, and draft a note
// that links the rest. A dialog over the current view, so closing it returns to the same cluster,
// results or note. Every note is read again when it opens (loadCollectedNotes).

import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { Dialog } from '../components/Dialog';
import { NotePeek } from '../components/NotePeek';
import { describeError, type DescribedError } from '../lib/describeError';
import { searchPassageLanding, type SearchPassageLanding } from '../lib/searchPassageLanding';
import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';
import { CollectedEntryRow } from './CollectedEntryRow';
import {
  clearCollectedNotes, closeCollectedNotesPanel, removeCollectedEntries, setCollectedQuestion, swapCollectedEntries,
  useCollectedNotesStore,
} from './collectedNotesStore';
import { collectedNotesPhrase, draftFromCollectedNotes, linksPhrase } from './draftFromCollected';
import { loadCollectedNotes, type CollectedNotesLoad, type LoadedCollectedNote } from './loadCollectedNotes';
import './CollectedNotes.css';

type PanelLoad =
  | { status: 'loading' }
  | { status: 'loaded'; load: CollectedNotesLoad }
  | { status: 'failed'; error: DescribedError };

/** Lives beside the views, not inside the button that opens it: clearing the list removes that. */
export function CollectedNotesPanelHost() {
  const panelOpen = useCollectedNotesStore((state) => state.panelOpen);
  return panelOpen ? <CollectedNotesPanel /> : null;
}

function passageLandingOf({ entry }: LoadedCollectedNote): SearchPassageLanding | null {
  return entry.passage && searchPassageLanding(entry.searchQuery, entry.passage);
}

function clearWithUndo() {
  const undo = clearCollectedNotes();
  closeCollectedNotesPanel();
  showToast({
    kind: 'info',
    message: 'Collected list cleared',
    action: { label: 'Undo', accessibleLabel: 'Undo: bring back the collected list', onAction: undo },
  });
}

function CollectedNotesPanel() {
  const entries = useCollectedNotesStore((state) => state.entries);
  const question = useCollectedNotesStore((state) => state.question);
  const [panelLoad, setPanelLoad] = useState<PanelLoad>({ status: 'loading' });
  const [drafting, setDrafting] = useState(false);
  const [draftError, setDraftError] = useState<DescribedError | null>(null);
  const [peeked, setPeeked] = useState<LoadedCollectedNote | null>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const questionHintId = useId();

  const check = useCallback(() => {
    let cancelled = false;
    setPanelLoad({ status: 'loading' });
    loadCollectedNotes(useCollectedNotesStore.getState().entries)
      .then((load) => { if (!cancelled) setPanelLoad({ status: 'loaded', load }); })
      .catch((error) => { if (!cancelled) setPanelLoad({ status: 'failed', error: describeError(error) }); });
    return () => { cancelled = true; };
  }, []);
  useEffect(() => check(), [check]);

  // Removing and reordering change the list, not the notes, so they need no new read.
  const load = panelLoad.status === 'loaded' ? panelLoad.load : null;
  const loadedByKey = new Map(load?.available.map((loaded) => [loaded.entry.key, loaded]));
  const shown = entries.flatMap((entry) => loadedByKey.get(entry.key) ?? []);
  const leftOutKeys = load?.leftOutKeys.filter((key) => entries.some((entry) => entry.key === key)) ?? [];

  const openNote = (loaded: LoadedCollectedNote) => {
    closeCollectedNotesPanel();
    const passageLanding = passageLandingOf(loaded);
    useStore.getState().openEditor(loaded.note.id, 'read', passageLanding ? { passageLanding } : undefined);
  };

  const remove = (index: number) => {
    removeCollectedEntries([shown[index].entry.key]);
    // The pressed button goes with its row: keep keyboard users in the list, on the row that took
    // its place (or the one before the last).
    const focusIndex = Math.min(index, shown.length - 2);
    requestAnimationFrame(() => {
      listRef.current?.children[focusIndex]?.querySelector<HTMLButtonElement>('button')?.focus();
    });
  };

  const draft = async () => {
    setDrafting(true);
    setDraftError(null);
    try {
      // On success the panel closes; otherwise nothing was left to link, and it shows why.
      setPanelLoad({ status: 'loaded', load: await draftFromCollectedNotes() });
    } catch (error) {
      setDraftError(describeError(error));
    } finally {
      setDrafting(false);
    }
  };

  return <>
    <Dialog
      open
      onClose={closeCollectedNotesPanel}
      title="Collected notes"
      size="lg"
      sheet
      dismissible={!drafting}
      className="collected-notes-panel"
      actions={<>
        {entries.length > 0 && (
          <button type="button" className="btn btn--ghost collected-notes-panel__clear" disabled={drafting} onClick={clearWithUndo}>Clear list</button>
        )}
        <button type="button" className="btn" disabled={drafting} onClick={closeCollectedNotesPanel}>Close</button>
        {shown.length > 0 && (
          <button type="button" className="btn btn--primary" disabled={drafting} onClick={() => { void draft(); }}>
            {drafting ? 'Drafting…' : `Draft with ${linksPhrase(shown.length)}`}
          </button>
        )}
      </>}
    >
      <p className="collected-notes-panel__hint">Kept for this session only. Draft a note to keep the list.</p>
      {panelLoad.status === 'loading' && <p className="collected-notes-panel__notice" role="status">Reading the collected notes…</p>}
      {panelLoad.status === 'failed' && <>
        <DescribedErrorMessage error={panelLoad.error} prefix="Could not check the collected notes: " />
        <div><button type="button" className="btn btn--sm" onClick={check}>Try again</button></div>
      </>}
      {leftOutKeys.length > 0 && (
        <div className="collected-notes-panel__left-out" role="status">
          <span>
            {collectedNotesPhrase(leftOutKeys.length)} left out: locked, hidden, kept out of search, in Trash, merged,
            deleted or unreadable.
          </span>
          <button type="button" className="btn btn--sm btn--ghost" disabled={drafting} onClick={() => removeCollectedEntries(leftOutKeys)}>
            {leftOutKeys.length === 1 ? 'Remove it' : 'Remove them'}
          </button>
        </div>
      )}
      {load && entries.length === 0 && <p className="collected-notes-panel__notice">Nothing collected.</p>}
      {shown.length > 0 && <>
        <label className="collected-notes-panel__question">
          <span>Question (optional)</span>
          <input
            type="text"
            value={question}
            placeholder="What are you comparing?"
            aria-describedby={questionHintId}
            disabled={drafting}
            onChange={(event) => setCollectedQuestion(event.target.value)}
          />
          <span className="collected-notes-panel__hint" id={questionHintId}>Becomes the new note’s title.</span>
        </label>
        <ul className="collected-notes-panel__list" aria-label="Collected notes" ref={listRef}>
          {shown.map((loaded, index) => {
            const moveNextTo = (neighbour: LoadedCollectedNote | undefined) => (
              neighbour ? () => swapCollectedEntries(loaded.entry.key, neighbour.entry.key) : null
            );
            return (
              <CollectedEntryRow
                key={loaded.entry.key}
                loaded={loaded}
                onOpen={() => openNote(loaded)}
                onPeek={() => setPeeked(loaded)}
                onRemove={() => remove(index)}
                onMoveUp={moveNextTo(shown[index - 1])}
                onMoveDown={moveNextTo(shown[index + 1])}
                listLocked={drafting}
              />
            );
          })}
        </ul>
      </>}
      {draftError && <DescribedErrorMessage error={draftError} prefix="Could not create the note: " />}
    </Dialog>
    {peeked && (
      <NotePeek
        noteId={peeked.note.id}
        fallbackTitle={peeked.label}
        passageLanding={passageLandingOf(peeked)}
        tableMatchQuery={peeked.entry.searchQuery}
        onClose={() => setPeeked(null)}
        onLeaveForNote={closeCollectedNotesPanel}
      />
    )}
  </>;
}
