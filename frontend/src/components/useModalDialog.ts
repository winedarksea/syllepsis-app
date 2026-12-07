// A real modal for dialogs portaled into document.body: everything else in the body is made inert
// (no clicks, no focus, hidden from assistive tech), Tab cycles inside the dialog, and Escape
// goes to the dialog's own close handler. Needed where the dialog holds text the user typed: a
// tab or click into the app behind it could navigate away and unmount the dialog.

import { useEffect, type RefObject } from 'react';

const FOCUSABLE_SELECTOR = [
  'a[href]', 'button:not([disabled])', 'input:not([disabled])', 'select:not([disabled])',
  'textarea:not([disabled])', '[tabindex]:not([tabindex="-1"])',
].join(',');

function focusableElementsIn(container: HTMLElement): HTMLElement[] {
  return [...container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)];
}

/** Make the body children other than `portalHost` inert while mounted; restores what was inert
 * before. */
function inertBackgroundExcept(portalHost: HTMLElement): () => void {
  const madeInert: Element[] = [];
  for (const sibling of [...document.body.children]) {
    if (sibling === portalHost || sibling.contains(portalHost) || sibling.hasAttribute('inert')) continue;
    sibling.setAttribute('inert', '');
    madeInert.push(sibling);
  }
  return () => { for (const element of madeInert) element.removeAttribute('inert'); };
}

/**
 * `dialogRef` is the dialog element; its top-level ancestor in document.body is the portal host
 * that stays interactive. `onEscape` should run the same path as the dialog's Cancel.
 */
export function useModalDialog(dialogRef: RefObject<HTMLElement | null>, onEscape: () => void) {
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    let portalHost: HTMLElement = dialog;
    while (portalHost.parentElement && portalHost.parentElement !== document.body) portalHost = portalHost.parentElement;
    const restoreBackground = inertBackgroundExcept(portalHost);
    const previouslyFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (!dialog.contains(document.activeElement)) dialog.focus();
    return () => {
      restoreBackground();
      previouslyFocused?.focus();
    };
  }, [dialogRef]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        // Editor and app shortcuts listen on window; the modal owns Escape while open.
        event.preventDefault();
        event.stopPropagation();
        onEscape();
        return;
      }
      if (event.key !== 'Tab') return;
      const focusable = focusableElementsIn(dialog);
      if (focusable.length === 0) {
        event.preventDefault();
        dialog.focus();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;
      if (!dialog.contains(active) || (event.shiftKey && (active === first || active === dialog))) {
        event.preventDefault();
        (event.shiftKey ? last : first).focus();
      } else if (!event.shiftKey && active === last) {
        event.preventDefault();
        first.focus();
      }
    };
    dialog.addEventListener('keydown', handleKeyDown);
    return () => dialog.removeEventListener('keydown', handleKeyDown);
  }, [dialogRef, onEscape]);
}
