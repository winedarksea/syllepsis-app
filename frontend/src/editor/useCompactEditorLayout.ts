import { useCallback, useState } from 'react';
import { EDITOR_RAIL_CONFIG } from './rail/editorRailConfig';

const COMPACT_EDITOR_WIDTH = 900;

function keepFocusedWritingSurfaceVisible(editor: HTMLDivElement) {
  const content = editor.querySelector('.editor-content');
  const focused = document.activeElement;
  if (!(focused instanceof HTMLElement) || !content?.contains(focused)) return;
  if (!focused.matches('input, textarea, [contenteditable="true"]')) return;

  const contentBounds = content.getBoundingClientRect();
  const focusedBounds = focused.getBoundingClientRect();
  if (focusedBounds.bottom > contentBounds.bottom || focusedBounds.top < contentBounds.top) {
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
  const writingBounds = focused.getBoundingClientRect();
  if (caretBounds.height && caretBounds.bottom > writingBounds.bottom) {
    focused.scrollTop += caretBounds.bottom - writingBounds.bottom;
  } else if (caretBounds.height && caretBounds.top < writingBounds.top) {
    focused.scrollTop += caretBounds.top - writingBounds.top;
  }
}

function observeVisibleEditorHeight(editor: HTMLDivElement) {
  const viewport = window.visualViewport;
  if (!viewport) return;
  let appliedOffset = 0;
  let frame = 0;

  const fitEditor = () => {
    cancelAnimationFrame(frame);
    // Android's keyboard can shrink and pan the visual viewport independently of layout.
    if (viewport.scale !== 1 || viewport.height >= window.innerHeight - 1) {
      appliedOffset = 0;
      editor.style.removeProperty('--editor-viewport-offset');
      editor.style.removeProperty('--editor-visual-height');
      return;
    }
    const editorTop = editor.getBoundingClientRect().top - appliedOffset;
    appliedOffset = viewport.offsetTop;
    editor.style.setProperty('--editor-viewport-offset', `${appliedOffset}px`);
    editor.style.setProperty('--editor-visual-height', `${Math.max(0, viewport.height - editorTop)}px`);
    frame = requestAnimationFrame(() => keepFocusedWritingSurfaceVisible(editor));
  };

  fitEditor();
  viewport.addEventListener('resize', fitEditor);
  viewport.addEventListener('scroll', fitEditor);
  editor.addEventListener('focusin', fitEditor);
  return () => {
    cancelAnimationFrame(frame);
    viewport.removeEventListener('resize', fitEditor);
    viewport.removeEventListener('scroll', fitEditor);
    editor.removeEventListener('focusin', fitEditor);
  };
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

  return { compact, railFits, observeEditorWidth };
}
