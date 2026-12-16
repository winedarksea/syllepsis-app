// Remembers the text last selected in the rendered note body (Edit's Lexical surface or Read's
// rendered markdown), so "Extract selection" still knows it after the click on its menu moved focus.
// Kept in a ref, not state: selection changes on every arrow key, and re-rendering the editor
// for each would be wasted work on slow phones.

import { useCallback, useEffect, useRef } from 'react';

/** The rendered body surfaces whose selections count. */
export const RENDERED_BODY_SELECTOR = '.lexical-content-editable, .editor-read-body';
/** The menus that offer Extract selection: More (its button and items) and the formatting toolbar's
 *  Insert. Clicking there may collapse or move the selection, and that must not forget the text. */
export const EXTRACT_MENU_SELECTOR = '.overflow-menu, .editor-format-toolbar, .editor-toolbar-menu-panel';

function elementOf(node: Node | EventTarget | null): Element | null {
  if (!(node instanceof Node)) return null;
  return node instanceof Element ? node : node.parentElement;
}

/** Returns a getter for the non-empty selection currently made inside the rendered body.
 *  Collapsing the selection, or moving it anywhere else (the title field, Source), clears it;
 *  only a selection change caused by using such a menu keeps it. */
export function useRenderedBodySelection(): () => string {
  const lastSelectedTextRef = useRef('');
  // Set by a pointer press or key press inside one of those menus, cleared by one anywhere else: the
  // selectionchange it causes fires afterwards, and on some WebViews the menu button never
  // takes focus, so `document.activeElement` alone cannot tell.
  const usingExtractMenuRef = useRef(false);
  useEffect(() => {
    const noteExtractMenuUse = (event: Event) => {
      usingExtractMenuRef.current = !!elementOf(event.target)?.closest(EXTRACT_MENU_SELECTOR);
    };
    const recordSelection = () => {
      const selection = document.getSelection();
      const anchorInBody = selection && selection.rangeCount > 0
        && elementOf(selection.anchorNode)?.closest(RENDERED_BODY_SELECTOR);
      if (selection && anchorInBody) {
        lastSelectedTextRef.current = selection.isCollapsed ? '' : selection.toString();
        return;
      }
      const focusInExtractMenu = !!document.activeElement?.closest(EXTRACT_MENU_SELECTOR);
      if (usingExtractMenuRef.current || focusInExtractMenu) return;
      lastSelectedTextRef.current = '';
    };
    document.addEventListener('pointerdown', noteExtractMenuUse, true);
    document.addEventListener('keydown', noteExtractMenuUse, true);
    document.addEventListener('selectionchange', recordSelection);
    return () => {
      document.removeEventListener('pointerdown', noteExtractMenuUse, true);
      document.removeEventListener('keydown', noteExtractMenuUse, true);
      document.removeEventListener('selectionchange', recordSelection);
    };
  }, []);
  return useCallback(() => lastSelectedTextRef.current, []);
}
