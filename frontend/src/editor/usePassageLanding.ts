// Applies a Search "Open here" request once the note's body has loaded: Find opens on the
// passage's match ("2 of 2") and Read mode scrolls to it. A passage no longer in the body (the
// note changed since the search) opens the note at the top with a notice and highlights nothing.

import { useEffect, useRef, useState } from 'react';
import { locatePassageFindTarget, type PassageFindTarget, type SearchPassageLanding } from '../lib/searchPassageLanding';
import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';

export const PASSAGE_NO_LONGER_IN_NOTE_MESSAGE =
  'That passage is no longer in the note (it changed after the search). Showing the note from the top.';

function pendingPassageLanding(noteId: string): SearchPassageLanding | null {
  const request = useStore.getState().editorPassageLandingRequest;
  return request?.noteId === noteId ? request.landing : null;
}

export function usePassageLanding({
  noteId, bodyLoaded, readModeText, openFindAt,
}: {
  noteId: string;
  /** False until the note (and not a PIN-locked placeholder) is in `readModeText`. */
  bodyLoaded: boolean;
  readModeText: string;
  openFindAt: (target: PassageFindTarget) => void;
}) {
  // Read at mount (the editor is keyed by note id) and kept here, so a Strict Mode effect re-run
  // still applies it after the store copy is cleared.
  const [landing] = useState(() => pendingPassageLanding(noteId));
  const appliedRef = useRef(false);
  useEffect(() => {
    // Cleared so a later open of this note by another route starts at the top. A request for
    // another note is stale too (that editor never mounted).
    if (useStore.getState().editorPassageLandingRequest) useStore.setState({ editorPassageLandingRequest: null });
  }, []);
  useEffect(() => {
    if (!landing || !bodyLoaded || appliedRef.current) return;
    appliedRef.current = true;
    const target = locatePassageFindTarget(readModeText, landing);
    if (target) openFindAt(target);
    else showToast({ kind: 'info', message: PASSAGE_NO_LONGER_IN_NOTE_MESSAGE });
  }, [landing, bodyLoaded, readModeText, openFindAt]);
}
