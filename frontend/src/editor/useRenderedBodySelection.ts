// Remembers the text last selected in the rendered note body (Edit's Lexical surface or Read's
// rendered markdown), so "Extract selection" still knows it after a menu click moved focus.
// Kept in a ref, not state: selection changes on every arrow key, and re-rendering the editor
// for each would be wasted work on slow phones.

import { useCallback, useEffect, useRef } from 'react';

/** The rendered body surfaces whose selections count. */
export const RENDERED_BODY_SELECTOR = '.lexical-content-editable, .editor-read-body';

function elementOf(node: Node | null): Element | null {
  if (!node) return null;
  return node instanceof Element ? node : node.parentElement;
}

/** Returns a getter for the last non-empty selection made inside the rendered body. Collapsing
 *  the selection inside the body clears it; a selection elsewhere (the More menu, the title
 *  field) leaves it as it was. */
export function useRenderedBodySelection(): () => string {
  const lastSelectedTextRef = useRef('');
  useEffect(() => {
    const recordSelection = () => {
      const selection = document.getSelection();
      if (!selection || selection.rangeCount === 0) return;
      const anchorInBody = elementOf(selection.anchorNode)?.closest(RENDERED_BODY_SELECTOR);
      if (!anchorInBody) return;
      lastSelectedTextRef.current = selection.isCollapsed ? '' : selection.toString();
    };
    document.addEventListener('selectionchange', recordSelection);
    return () => document.removeEventListener('selectionchange', recordSelection);
  }, []);
  return useCallback(() => lastSelectedTextRef.current, []);
}
