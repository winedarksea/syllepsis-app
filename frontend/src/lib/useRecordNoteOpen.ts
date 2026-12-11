// Records each note the editor shows as one open (Evergreen/Dusty badges), whatever route opened
// it: Notebox, search, link, sidebar or Prev/Next all end in the editor's note load.
//
// One view counts once: the editor reloads the same note after an external change, and StrictMode
// re-runs the load effect, so a repeat for the note this editor last recorded is skipped. The ref
// lives as long as the editor, so leaving the editor and opening the note again counts again.

import { useCallback, useRef } from 'react';
import { noteboxBadgesApi } from './noteboxBadgesApi';

export function useRecordNoteOpen(): (noteId: string) => void {
  const lastRecordedNoteIdRef = useRef<string | null>(null);
  return useCallback((noteId: string) => {
    if (lastRecordedNoteIdRef.current === noteId) return;
    lastRecordedNoteIdRef.current = noteId;
    // Best effort: a missed count only weakens a badge, and must never disturb the editor.
    noteboxBadgesApi.recordNoteOpen(noteId).catch(() => {});
  }, []);
}
