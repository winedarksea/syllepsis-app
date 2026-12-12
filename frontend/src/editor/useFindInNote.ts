// Find-in-note state for the editor: the pattern, matches over the text the current mode shows,
// match navigation (including selecting a source-mode match), and the Cmd/Ctrl+F shortcut.

import { useCallback, useEffect, useMemo, useState, type RefObject } from 'react';
import { APP_SHORTCUTS, useAppShortcut } from '../lib/appShortcuts';
import type { NoteScreenMode } from '../types';
import { centerTextareaSelection } from './EditorChrome';
import { clampFindIndex, findLiteralMatches } from './find';

export function useFindInNote({
  noteId,
  mode,
  rawText,
  editModeSearchText,
  readModeText,
  rawTextareaRef,
  rawTextRef,
}: {
  noteId: string;
  mode: NoteScreenMode;
  rawText: string;
  /** Plain text of the Lexical body (edit mode searches what is shown, not the markdown). */
  editModeSearchText: string;
  readModeText: string;
  rawTextareaRef: RefObject<HTMLTextAreaElement | null>;
  rawTextRef: RefObject<string>;
}) {
  const [findOpen, setFindOpen] = useState(false);
  const [findPattern, setFindPattern] = useState('');
  const [findIndex, setFindIndex] = useState(0);
  const [findHasNavigated, setFindHasNavigated] = useState(false);
  const [findNavigationRequest, setFindNavigationRequest] = useState(0);

  const findSearchText = mode === 'source' ? rawText : mode === 'edit' ? editModeSearchText : readModeText;
  const findMatches = useMemo(
    () => findLiteralMatches(findSearchText, findPattern),
    [findPattern, findSearchText],
  );
  const findMatchCount = findMatches.length;
  const activeFindMatch = findMatches[findIndex] ?? null;

  const moveFind = useCallback((direction: 1 | -1) => {
    if (findMatchCount === 0) return;
    setFindIndex((current) => (findHasNavigated
      ? (current + direction + findMatchCount) % findMatchCount
      : direction === 1 ? 0 : findMatchCount - 1));
    setFindHasNavigated(true);
    setFindNavigationRequest((request) => request + 1);
  }, [findHasNavigated, findMatchCount]);

  useEffect(() => {
    setFindIndex(0);
    setFindHasNavigated(false);
  }, [findPattern, mode, noteId]);

  useEffect(() => {
    setFindIndex((current) => clampFindIndex(current, findMatchCount));
  }, [findMatchCount]);

  useEffect(() => {
    if (mode !== 'source' || !activeFindMatch || !findHasNavigated) return;
    requestAnimationFrame(() => {
      const textarea = rawTextareaRef.current;
      if (!textarea) return;
      textarea.focus();
      textarea.setSelectionRange(activeFindMatch.start, activeFindMatch.end);
      centerTextareaSelection(textarea, rawTextRef.current, activeFindMatch.start);
    });
  }, [activeFindMatch, findHasNavigated, findNavigationRequest, mode, rawTextRef, rawTextareaRef]);

  useAppShortcut({ ...APP_SHORTCUTS.findInNote, handler: () => setFindOpen(true) });

  return {
    findOpen,
    setFindOpen,
    findPattern,
    setFindPattern,
    findIndex,
    findMatchCount,
    activeFindMatch,
    findHasNavigated,
    findNavigationRequest,
    moveFind,
  };
}
