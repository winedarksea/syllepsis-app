// Connects the open editor to the reading trail: reports the note's live mode, title and scroll
// for the moment another note is followed from it, and puts back the scroll Back recorded when
// this note is reopened from the trail.

import { useEffect, useRef, useState } from 'react';
import { registerOpenNotePositionReader } from '../lib/readingTrail';
import { useStore } from '../lib/store';
import { noteListTitle } from '../lib/utils';
import type { NoteScreenMode } from '../types';
import { captureEditorScrollOffsets, EDITOR_ROOT_SELECTOR, restoreEditorScrollOffsets } from './readingTrailScroll';

export interface ReadingTrailPositionSource {
  noteId: string;
  mode: NoteScreenMode;
  title: string;
  /** With the body, names an untitled note in "Back to “…”" the way its list row does. */
  summary?: string;
  /** The text as typed so far: read only when the writer leaves, so typing does not re-scan it. */
  readBody: () => string;
  /** PIN-locked notes are named by their title alone, as in the list, so locked text never leaks. */
  pinLocked?: boolean;
}

/** Returns whether Back brought the writer to this note. */
export function useReadingTrailPosition({ noteId, mode, title, summary, readBody, pinLocked }: ReadingTrailPositionSource): boolean {
  const latest = useRef({ mode, title, summary, readBody, pinLocked });
  useEffect(() => {
    latest.current = { mode, title, summary, readBody, pinLocked };
  });

  useEffect(() => registerOpenNotePositionReader(() => {
    const { readBody: readLatestBody, pinLocked: locked, ...shown } = latest.current;
    return {
      noteId,
      mode: shown.mode,
      title: noteListTitle({ ...shown, body: locked ? undefined : readLatestBody(), pin_locked: locked }),
      scrollOffsets: captureEditorScrollOffsets(document.querySelector(EDITOR_ROOT_SELECTOR)),
    };
  }), [noteId]);

  // Read at mount (the editor is keyed by note id) and kept here, so a Strict Mode effect re-run
  // still restores after the store copy is cleared.
  const [scrollToRestore] = useState(() => {
    const restore = useStore.getState().readingTrail.scrollToRestore;
    return restore?.noteId === noteId ? restore.scrollOffsets : null;
  });
  useEffect(() => {
    if (!scrollToRestore) return;
    // Cleared from the store so a later open of this note by another route starts at the top.
    const { readingTrail } = useStore.getState();
    if (readingTrail.scrollToRestore?.noteId === noteId) {
      useStore.setState({ readingTrail: { ...readingTrail, scrollToRestore: null } });
    }
    return restoreEditorScrollOffsets(scrollToRestore);
  }, [noteId, scrollToRestore]);
  return scrollToRestore !== null;
}
