import { useCallback, useRef } from 'react';
import { useStore } from '../lib/store';
import { useBackLayer } from '../lib/backLayers';
import { trailWithNextStopChecked } from '../lib/readingTrailStopCheck';
import { useReadingTrailPosition, type ReadingTrailPositionSource } from './useReadingTrailPosition';

export function useNoteBackNavigation(
  persistBeforeLeaving: () => Promise<boolean>,
  closeEditor: () => void,
  dismissTransientPanel: () => boolean,
  /** The open note's place, so Back from a note followed out of it can return here. */
  readingTrailPosition: ReadingTrailPositionSource,
) {
  const returnedWithBack = useReadingTrailPosition(readingTrailPosition);
  const leaving = useRef(false);

  const handleBack = useCallback(async () => {
    if (leaving.current) return;
    leaving.current = true;
    const { editingNoteId, view } = useStore.getState();
    try {
      if (!(await persistBeforeLeaving())) return;
      // A late save or lookup must not close a different note or view opened while it was pending.
      const stillShowsThisNote = () => {
        const current = useStore.getState();
        return current.editingNoteId === editingNoteId && current.view === view;
      };
      if (!stillShowsThisNote()) return;
      const trailBeforeCheck = useStore.getState().readingTrail;
      const checkedTrail = await trailWithNextStopChecked(trailBeforeCheck, editingNoteId);
      if (!stillShowsThisNote()) return;
      if (checkedTrail !== trailBeforeCheck && useStore.getState().readingTrail === trailBeforeCheck) {
        useStore.setState({ readingTrail: checkedTrail });
      }
      closeEditor();
    } finally {
      leaving.current = false;
    }
  }, [closeEditor, persistBeforeLeaving]);

  // The open note is the base page layer: dialogs, menus and the drawer sit above it and take
  // Back first (lib/backLayers). Here Back closes Find or Details, else leaves the note.
  useBackLayer(true, () => {
    if (!dismissTransientPanel()) void handleBack();
  }, 'page');

  return { handleBack, returnedWithBack };
}
