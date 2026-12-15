// Edit mode replaces the shown body with its exported markdown as soon as it opens, and that may
// differ from the stored text byte for byte (an unclosed fence gets closed) though nobody typed.
// This remembers what the stored body exports to, so shown text can be told apart from an edit.

import { useCallback, useRef, useState } from 'react';
import type { NoteDto } from '../types';
import { hasLifecycleLock } from './lockedDraft';

interface UneditedBodyExport {
  storedBody: string;
  exportedBody: string;
}

function isStoredText(text: string, storedBody: string, known: UneditedBodyExport | null): boolean {
  return text === storedBody || (known?.storedBody === storedBody && known.exportedBody === text);
}

export function useUneditedBodyExport() {
  const [known, setKnown] = useState<UneditedBodyExport | null>(null);
  const openedRef = useRef<{ openedText: string; storedBody: string } | null>(null);

  /** The editor was filled with `openedText`; its next export is of unedited text. */
  const bodyOpenedInEditor = useCallback((openedText: string, storedBody: string) => {
    openedRef.current = { openedText, storedBody };
  }, []);
  /** An edit came before that export, which therefore says nothing about the stored text. */
  const bodyEditedInEditor = useCallback(() => { openedRef.current = null; }, []);
  const bodyExported = useCallback((exportedBody: string) => {
    const opened = openedRef.current;
    openedRef.current = null;
    if (!opened) return;
    const { openedText, storedBody } = opened;
    setKnown((current) => (isStoredText(openedText, storedBody, current) ? { storedBody, exportedBody } : current));
  }, []);

  /** The text a fact-check of the note is compared with: the stored body until the writer edits
   * it. A lifecycle-locked note's draft is not its text yet, and a table's text is not its body
   * (null: nothing to compare). */
  const textForFactCheck = useCallback((note: NoteDto, shownText: string): string | null => {
    if (note.type === 'table') return null;
    return hasLifecycleLock(note) || isStoredText(shownText, note.body, known) ? note.body : shownText;
  }, [known]);

  return { bodyOpenedInEditor, bodyEditedInEditor, bodyExported, textForFactCheck };
}
