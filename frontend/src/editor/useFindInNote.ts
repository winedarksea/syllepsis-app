// Find-in-note state for the editor: the pattern, matches over the text the current mode shows,
// match navigation (including selecting a source-mode match), the Cmd/Ctrl+F shortcut, and
// opening on a Search passage (usePassageLanding). Each mode counts in the text it highlights in:
// Source the raw markdown, Edit the Lexical text nodes (LexicalFindPlugin reports them), Read the
// rendered text nodes (MarkdownRenderer reports them). A landed search passage stays marked in
// Read mode while Find stays open on it: it answers "where was that", so it must not fade while
// the reader is still looking, and closing Find is the reader's own "done". With no match to open
// Find on, Find stays closed (an empty or earlier pattern would be noise) and the mark lasts until
// Find is next opened and closed. An edit drops it (the range is for the markdown it was located in).

import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from 'react';
import type { PassageFindTarget } from '../lib/searchPassageLanding';
import type { RenderedPassageRange, SearchPassageArrival } from '../lib/searchPassageRange';
import { APP_SHORTCUTS, useAppShortcut } from '../lib/appShortcuts';
import type { NoteScreenMode } from '../types';
import { centerTextareaSelection } from './EditorChrome';
import { clampFindIndex, findLiteralMatches } from './find';
import { usePassageLanding } from './usePassageLanding';
import type { RenderedFindText } from './renderedFindText';

export function useFindInNote({
  noteId,
  mode,
  rawText,
  readModeText,
  rawTextareaRef,
  rawTextRef,
  bodyLoaded,
}: {
  noteId: string;
  mode: NoteScreenMode;
  rawText: string;
  /** The markdown Read mode renders; a rendered text for other markdown is stale. */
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
  // Bumped by Cmd/Ctrl+F: an already open Find bar takes focus again.
  const [findFocusRequest, setFindFocusRequest] = useState(0);
  const [editModeSearchText, setEditModeSearchText] = useState('');
  const [renderedRead, setRenderedRead] = useState<RenderedFindText | null>(null);
  // The renderer reports on every highlight pass; an unchanged text must not re-render the editor.
  const reportRenderedReadText = useCallback((next: RenderedFindText) => setRenderedRead((current) => (
    current && current.markdown === next.markdown && current.text === next.text ? current : next
  )), []);
  const renderedReadText = renderedRead?.markdown === readModeText ? renderedRead : null;

  const findSearchText = mode === 'source' ? rawText : mode === 'edit' ? editModeSearchText : renderedReadText?.text ?? '';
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
  const [landedPassage, setLandedPassage] = useState<RenderedPassageRange | null>(null);
  // Whether closing Find ends the mark: from the landing's own Find, or once Find opens after a
  // landing that left it closed.
  const findClosingEndsMarkRef = useRef(true);
  const arrive = useCallback(({ findTarget, passageHighlight }: SearchPassageArrival) => {
    findClosingEndsMarkRef.current = findTarget !== null;
    if (findTarget) openFindAt(findTarget);
    setLandedPassage(passageHighlight);
  }, [openFindAt]);
  usePassageLanding({ noteId, bodyLoaded, renderedReadText, arrive });
  useEffect(() => {
    if (findOpen) findClosingEndsMarkRef.current = true;
    else if (findClosingEndsMarkRef.current) setLandedPassage(null);
  }, [findOpen]);
  const passageHighlight = landedPassage?.markdown === readModeText ? landedPassage : null;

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
    setFindFocusRequest((request) => request + 1);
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
    focusRequest: findFocusRequest,
    onPatternChange: setFindPattern,
    onNext: () => moveFind(1),
    onPrevious: () => moveFind(-1),
    onClose: () => setFindOpen(false),
  };

  /** Spread onto Read mode's MarkdownRenderer. */
  const readModeFindProps = {
    findPattern, findMatchIndex: findIndex, onRenderedText: reportRenderedReadText, passageHighlight,
  };
  /** Spread onto LexicalFindPlugin: it reports the text it selects matches in while Find is open. */
  const editModeFindProps = {
    activeMatch: activeFindMatch,
    enabled: findOpen && mode === 'edit' && findHasNavigated,
    navigationRequest: findNavigationRequest,
    reportSearchText: findOpen && mode === 'edit' ? setEditModeSearchText : null,
  };

  return {
    findBarProps,
    readModeFindProps,
    editModeFindProps,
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
