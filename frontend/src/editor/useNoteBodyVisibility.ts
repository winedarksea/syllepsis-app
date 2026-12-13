// Whether the open note's body (or its placeholder) is on screen yet. Secondary loads wait for it,
// and a followed link's heading jump needs the body to be there before it can look for the heading.

import { useCallback, useEffect, useState } from 'react';
import { markNoteBodyVisible } from '../lib/ipcTiming';
import type { NoteDto, NoteScreenMode } from '../types';

export interface NoteBodyVisibility {
  bodyVisible: boolean;
  /** For MarkdownRenderer's `onRendered`: Read mode reports its own first paint. */
  reportBodyRendered: () => void;
}

export function useNoteBodyVisibility(noteId: string, mode: NoteScreenMode, note: NoteDto | null): NoteBodyVisibility {
  const [bodyVisible, setBodyVisible] = useState(false);
  const reportBodyRendered = useCallback(() => setBodyVisible(true), []);
  useEffect(() => {
    if (!note) return;
    // Read mode shows text notes through MarkdownRenderer, which reports its own first paint.
    const readModeRendersMarkdown = mode === 'read'
      && !(note.pin_locked && !note.unlocked)
      && note.type !== 'picture' && note.type !== 'drawing';
    if (!readModeRendersMarkdown) setBodyVisible(true);
  }, [mode, note]);
  useEffect(() => {
    if (bodyVisible) markNoteBodyVisible(noteId);
  }, [bodyVisible, noteId]);
  return { bodyVisible, reportBodyRendered };
}
