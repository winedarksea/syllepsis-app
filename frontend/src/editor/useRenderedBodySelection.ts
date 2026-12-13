// Remembers the text last selected in the rendered note body (Edit's Lexical surface or Read's
// rendered markdown), so "Extract selection" still knows it after the More-menu click moved focus.
// Kept in a ref, not state: selection changes on every arrow key, and re-rendering the editor
// for each would be wasted work on slow phones.

import { useCallback, useEffect, useRef } from 'react';

/** The rendered body surfaces whose selections count. */
export const RENDERED_BODY_SELECTOR = '.lexical-content-editable, .editor-read-body';
/** The More menu (its button and items). Clicking there may collapse or move the selection, and
 *  that must not forget the text the menu's Extract selection acts on. */
export const MORE_MENU_SELECTOR = '.overflow-menu';

function elementOf(node: Node | EventTarget | null): Element | null {
  if (!(node instanceof Node)) return null;
  return node instanceof Element ? node : node.parentElement;
}

/** Returns a getter for the non-empty selection currently made inside the rendered body.
 *  Collapsing the selection, or moving it anywhere else (the title field, Source), clears it;
 *  only a selection change caused by using the More menu keeps it. */
export function useRenderedBodySelection(): () => string {
  const lastSelectedTextRef = useRef('');
  // Set by a pointer press or key press inside the More menu, cleared by one anywhere else: the
  // selectionchange it causes fires afterwards, and on some WebViews the menu button never
  // takes focus, so `document.activeElement` alone cannot tell.
  const usingMoreMenuRef = useRef(false);
  useEffect(() => {
    const noteMoreMenuUse = (event: Event) => {
      usingMoreMenuRef.current = !!elementOf(event.target)?.closest(MORE_MENU_SELECTOR);
    };
    const recordSelection = () => {
      const selection = document.getSelection();
      const anchorInBody = selection && selection.rangeCount > 0
        && elementOf(selection.anchorNode)?.closest(RENDERED_BODY_SELECTOR);
      if (selection && anchorInBody) {
        lastSelectedTextRef.current = selection.isCollapsed ? '' : selection.toString();
        return;
      }
      const focusInMoreMenu = !!document.activeElement?.closest(MORE_MENU_SELECTOR);
      if (usingMoreMenuRef.current || focusInMoreMenu) return;
      lastSelectedTextRef.current = '';
    };
    document.addEventListener('pointerdown', noteMoreMenuUse, true);
    document.addEventListener('keydown', noteMoreMenuUse, true);
    document.addEventListener('selectionchange', recordSelection);
    return () => {
      document.removeEventListener('pointerdown', noteMoreMenuUse, true);
      document.removeEventListener('keydown', noteMoreMenuUse, true);
      document.removeEventListener('selectionchange', recordSelection);
    };
  }, []);
  return useCallback(() => lastSelectedTextRef.current, []);
}
