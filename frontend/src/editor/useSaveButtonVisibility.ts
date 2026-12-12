// The editor's Save button appears only while there is something to save (unsaved edits, a save
// running, or a failed save to retry); a clean note shows just the "Saved" status. Hiding the
// button must not strand keyboard focus: pressing Save with the keyboard and then watching it
// vanish would otherwise drop focus to the page body.

import { useCallback, useLayoutEffect, useRef, type RefObject } from 'react';

export interface SaveButtonState {
  dirty: boolean;
  saving: boolean;
  saveFailed: boolean;
}

export function shouldShowSaveButton({ dirty, saving, saveFailed }: SaveButtonState): boolean {
  return dirty || saving || saveFailed;
}

/** Returns a callback for the button's click: it records whether focus was on the button, and
 * once the button hides, focus moves to `fallbackFocusTarget()` only if it was lost with it (the
 * person did not move on meanwhile, e.g. back into the note). */
export function useSaveButtonFocusHandoff(
  shown: boolean,
  saveButtonRef: RefObject<HTMLButtonElement | null>,
  fallbackFocusTarget: () => HTMLElement | null,
): () => void {
  const focusWasOnSaveButtonRef = useRef(false);
  const fallbackFocusTargetRef = useRef(fallbackFocusTarget);
  useLayoutEffect(() => {
    fallbackFocusTargetRef.current = fallbackFocusTarget;
  });

  const noteSaveButtonActivation = useCallback(() => {
    focusWasOnSaveButtonRef.current = document.activeElement === saveButtonRef.current;
  }, [saveButtonRef]);

  useLayoutEffect(() => {
    if (shown || !focusWasOnSaveButtonRef.current) return;
    focusWasOnSaveButtonRef.current = false;
    const active = document.activeElement;
    if (active && active !== document.body) return;
    fallbackFocusTargetRef.current()?.focus({ preventScroll: true });
  }, [shown]);

  return noteSaveButtonActivation;
}
