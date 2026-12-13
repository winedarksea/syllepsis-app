// Keeps an open dialog inside the part of the screen the soft keyboard leaves visible. Subscribing
// keeps --visual-viewport-height / --visual-viewport-offset-top live, which Dialog.css sizes the
// backdrop with; the panel's body scrolls and its title and actions row stay in view. When the
// visible area shrinks, the focused field is scrolled back into the body's visible part.

import { useEffect, type RefObject } from 'react';
import { useVisualViewport } from '../lib/useVisualViewport';

export function useDialogViewportFit(panelRef: RefObject<HTMLElement | null>) {
  const { keyboardOpen, height } = useVisualViewport();

  useEffect(() => {
    const focused = document.activeElement;
    if (!(focused instanceof HTMLElement) || focused === panelRef.current) return;
    if (!panelRef.current?.contains(focused)) return;
    // jsdom has no scrollIntoView; browsers and the Android WebView do.
    focused.scrollIntoView?.({ block: 'nearest' });
  }, [keyboardOpen, height, panelRef]);

  return { keyboardOpen };
}
