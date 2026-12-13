// Find-in-note state for the editor: the pattern, matches over the text the current mode shows,
// match navigation (including selecting a source-mode match), the Cmd/Ctrl+F shortcut, and
// opening on a Search passage (usePassageLanding).

import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from 'react';
import type { PassageFindTarget } from '../lib/searchPassageLanding';
import { APP_SHORTCUTS, useAppShortcut } from '../lib/appShortcuts';
import type { NoteScreenMode } from '../types';
import { centerTextareaSelection } from './EditorChrome';
import { clampFindIndex, findLiteralMatches } from './find';
import { usePassageLanding } from './usePassageLanding';

export function useFindInNote({
  noteId,
  mode,
  rawText,
  editModeSearchText,
  readModeText,
  rawTextareaRef,
  rawTextRef,
  bodyLoaded,
}: {
  noteId: string;
  mode: NoteScreenMode;
  rawText: string;
  /** Plain text of the Lexical body (edit mode searches what is shown, not the markdown). */
  editModeSearchText: string;
  readModeText: string;
  rawTextareaRef: RefObject<HTMLTextAreaElement | null>;
  rawTextRef: RefObject<string>;
  /** The note's body (not a PIN-locked placeholder) is in the texts above. */
  bodyLoaded: boolean;
}) {
  const [findOpen, setFindOpen] = useState(false);
  const [findPattern, setFindPattern] = useState('');
  const [findIndex, setFindIndex] = useState(0);
  const [findHasNavigated, setFindHasNavigated] = useState(false);
  const [findNavigationRequest, setFindNavigationRequest] = useState(0);
  // Opened by Search rather than by the reader: the find input must not take focus (on a phone the
  // keyboard would cover the passage it just scrolled to).
  const [findOpenedForPassage, setFindOpenedForPassage] = useState(false);
  // The match a passage landing asked for; the pattern-change reset below starts there, not at 0.
  const pendingLandingIndexRef = useRef<number | null>(null);
  const findPatternRef = useRef(findPattern);
  findPatternRef.current = findPattern;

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
    const landingIndex = pendingLandingIndexRef.current;
    pendingLandingIndexRef.current = null;
    setFindIndex(landingIndex ?? 0);
    setFindHasNavigated(landingIndex !== null);
  }, [findPattern, mode, noteId]);

  const openFindAt = useCallback(({ pattern, matchIndex }: PassageFindTarget) => {
    // An unchanged pattern does not re-run the reset, so the index is set directly as well.
    if (pattern !== findPatternRef.current) pendingLandingIndexRef.current = matchIndex;
    setFindOpenedForPassage(true);
    setFindOpen(true);
    setFindPattern(pattern);
    setFindIndex(matchIndex);
    setFindHasNavigated(true);
    setFindNavigationRequest((request) => request + 1);
  }, []);
  usePassageLanding({ noteId, bodyLoaded, readModeText, openFindAt });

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

  const openFindForReader = useCallback(() => {
    setFindOpenedForPassage(false);
    setFindOpen(true);
  }, []);
  /** The header's Find button. */
  const toggleFind = useCallback(() => {
    setFindOpenedForPassage(false);
    setFindOpen((open) => !open);
  }, []);
  useAppShortcut({ ...APP_SHORTCUTS.findInNote, handler: openFindForReader });

  const findBarProps = {
    pattern: findPattern,
    matchCount: findMatchCount,
    matchIndex: findIndex,
    autoFocus: !findOpenedForPassage,
    onPatternChange: setFindPattern,
    onNext: () => moveFind(1),
    onPrevious: () => moveFind(-1),
    onClose: () => setFindOpen(false),
  };

  return {
    findBarProps,
    toggleFind,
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
