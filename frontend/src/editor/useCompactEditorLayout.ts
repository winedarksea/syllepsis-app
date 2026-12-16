import { useCallback, useState, useSyncExternalStore } from 'react';
import { EDITOR_RAIL_CONFIG } from './rail/editorRailConfig';
import { getVisualViewportSnapshot, subscribeToVisualViewport, type VisualViewportMetrics } from '../lib/useVisualViewport';

const COMPACT_EDITOR_WIDTH = 900;

function keepFocusedWritingSurfaceVisible(editor: HTMLDivElement) {
  const content = editor.querySelector('.editor-content');
  const focused = document.activeElement;
  if (!(focused instanceof HTMLElement) || !content?.contains(focused)) return;
  if (!focused.matches('input, textarea, [contenteditable="true"]')) return;

  const contentBounds = content.getBoundingClientRect();
  const focusedBounds = focused.getBoundingClientRect();
  // A phone's Edit body has no scroller of its own: it runs past the fold by design, and only the
  // caret below needs to be in view.
  const bodyScrollsWithContent = focused.isContentEditable && getComputedStyle(focused).overflowY === 'visible';
  if (!bodyScrollsWithContent && (focusedBounds.bottom > contentBounds.bottom || focusedBounds.top < contentBounds.top)) {
    content.scrollTop += focusedBounds.top - contentBounds.top;
  }

  if (!focused.isContentEditable) return;
  const selection = window.getSelection();
  const focusNode = selection?.focusNode;
  if (!selection?.rangeCount || !focusNode || !focused.contains(focusNode)) return;
  const caret = selection.getRangeAt(0).cloneRange();
  caret.setEnd(focusNode, selection.focusOffset);
  caret.collapse(false);
  const caretBounds = caret.getBoundingClientRect();
  const writingScroller = bodyScrollsWithContent ? content : focused;
  const writingBounds = writingScroller.getBoundingClientRect();
  if (caretBounds.height && caretBounds.bottom > writingBounds.bottom) {
    writingScroller.scrollTop += caretBounds.bottom - writingBounds.bottom;
  } else if (caretBounds.height && caretBounds.top < writingBounds.top) {
    writingScroller.scrollTop += caretBounds.top - writingBounds.top;
  }
}

function observeVisibleEditorHeight(editor: HTMLDivElement) {
  if (!window.visualViewport) return;
  let appliedOffset = 0;
  let frame = 0;

  const fitEditor = (metrics: VisualViewportMetrics) => {
    cancelAnimationFrame(frame);
    if (!metrics.shrunk) {
      appliedOffset = 0;
      editor.style.removeProperty('--editor-viewport-offset');
      editor.style.removeProperty('--editor-visual-height');
      return;
    }
    const editorTop = editor.getBoundingClientRect().top - appliedOffset;
    appliedOffset = metrics.offsetTop;
    editor.style.setProperty('--editor-viewport-offset', `${appliedOffset}px`);
    editor.style.setProperty('--editor-visual-height', `${Math.max(0, metrics.height - editorTop)}px`);
    frame = requestAnimationFrame(() => keepFocusedWritingSurfaceVisible(editor));
  };
  const fitEditorToCurrentViewport = () => fitEditor(getVisualViewportSnapshot());

  const unsubscribe = subscribeToVisualViewport(fitEditor);
  fitEditorToCurrentViewport();
  editor.addEventListener('focusin', fitEditorToCurrentViewport);
  return () => {
    cancelAnimationFrame(frame);
    unsubscribe();
    editor.removeEventListener('focusin', fitEditorToCurrentViewport);
  };
}

// A boolean snapshot, so the editor re-renders only when the keyboard opens or closes, not on
// every visible-height change while it animates.
function readKeyboardOpen() {
  return getVisualViewportSnapshot().keyboardOpen;
}

export function useCompactEditorLayout() {
  const [compact, setCompact] = useState(false);
  // Wide enough to dock the rail (Outline, Related, Links, Commentary) beside the note.
  const [railFits, setRailFits] = useState(false);
  const observeEditorWidth = useCallback((element: HTMLDivElement | null) => {
    if (!element) return;
    const update = (width: number) => {
      if (width <= 0) return;
      setCompact(width < COMPACT_EDITOR_WIDTH);
      setRailFits(width >= EDITOR_RAIL_CONFIG.minimumEditorWidthForRailPixels);
    };
    update(element.getBoundingClientRect().width || window.innerWidth);
    const observer = typeof ResizeObserver === 'undefined' ? null
      : new ResizeObserver(([entry]) => update(entry.contentRect.width));
    observer?.observe(element);
    const disconnectVisibleHeightObserver = observeVisibleEditorHeight(element);
    return () => {
      observer?.disconnect();
      disconnectVisibleHeightObserver?.();
    };
  }, []);

  const keyboardOpen = useSyncExternalStore(subscribeToVisualViewport, readKeyboardOpen);
  // While typing on a phone the keyboard takes about half the screen, so secondary chrome (the
  // Related strip, most of the property strip) steps aside until it closes.
  const compactWhileTyping = compact && keyboardOpen;

  return { compact, railFits, observeEditorWidth, compactWhileTyping };
}
