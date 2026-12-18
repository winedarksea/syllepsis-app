// Applies a Search "Open here" request once the note's body is rendered in Read mode: the whole
// passage is marked and scrolled to (located from its body range, lib/searchPassageRange), and
// Find opens on its match ("2 of 2"), counted in the rendered text it highlights. A range that no
// longer fits still lands by the quote, without the passage mark. A passage no longer in the body
// (the note changed since the search) opens the note at the top with a notice and marks nothing.

import { useEffect, useRef, useState } from 'react';
import type { SearchPassageLanding } from '../lib/searchPassageLanding';
import { arriveAtSearchPassage, type SearchPassageArrival } from '../lib/searchPassageRange';
import type { RenderedFindText } from './renderedFindText';
import { useStore } from '../lib/store';
import { showToast } from '../lib/toastStore';

export const PASSAGE_NO_LONGER_IN_NOTE_MESSAGE =
  'That passage is no longer in the note (it changed after the search). Showing the note from the top.';

function pendingPassageLanding(noteId: string): SearchPassageLanding | null {
  const request = useStore.getState().editorPassageLandingRequest;
  return request?.noteId === noteId ? request.landing : null;
}

export function usePassageLanding({
  noteId, bodyLoaded, renderedReadText, arrive,
}: {
  noteId: string;
  /** False until the note (and not a PIN-locked placeholder) is the Read-mode markdown. */
  bodyLoaded: boolean;
  /** The rendered Read-mode body, null until a render of the current markdown is on screen. */
  renderedReadText: RenderedFindText | null;
  /** Called once, with at least one of the two set. */
  arrive: (arrival: SearchPassageArrival) => void;
}) {
  // Read at mount (the editor is keyed by note id) and kept here, so a Strict Mode effect re-run
  // still applies it after the store copy is cleared.
  const [landing] = useState(() => pendingPassageLanding(noteId));
  const appliedRef = useRef(false);
  // Not reset by effect re-runs: only leaving the note abandons a landing still being located.
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);
  useEffect(() => {
    // Cleared so a later open of this note by another route starts at the top. A request for
    // another note is stale too (that editor never mounted).
    if (useStore.getState().editorPassageLandingRequest) useStore.setState({ editorPassageLandingRequest: null });
  }, []);
  useEffect(() => {
    if (!landing || !bodyLoaded || !renderedReadText || appliedRef.current) return;
    appliedRef.current = true;
    void arriveAtSearchPassage(renderedReadText, landing).then((arrival) => {
      if (!mountedRef.current) return;
      if (arrival.findTarget || arrival.passageHighlight) arrive(arrival);
      else showToast({ kind: 'info', message: PASSAGE_NO_LONGER_IN_NOTE_MESSAGE });
    });
  }, [landing, bodyLoaded, renderedReadText, arrive]);
}
