// The editor's Save button appears only while there is something to save (unsaved edits, a save
// running, or a failed save to retry); a clean note shows just the "Saved" status. Hiding the
// button must not strand keyboard focus: pressing Save with the keyboard and then watching it
// vanish would otherwise drop focus to the page body.

import { useCallback, useEffect, useLayoutEffect, useRef, type RefObject } from 'react';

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
 * person did not move on meanwhile, e.g. back into the note). The record is dropped as soon as the
 * person moves on, i.e. focus leaves Save for another element or they press a key or the pointer,
 * so a Save that stays visible (typing continued during the save) cannot steal focus later. */
export function useSaveButtonFocusHandoff(
  shown: boolean,
  saveButtonRef: RefObject<HTMLButtonElement | null>,
  fallbackFocusTarget: () => HTMLElement | null,
): () => void {
  const focusWasOnSaveButtonRef = useRef(false);
  const stopWatchingForMoveOnRef = useRef<(() => void) | null>(null);
  const fallbackFocusTargetRef = useRef(fallbackFocusTarget);
  useLayoutEffect(() => {
    fallbackFocusTargetRef.current = fallbackFocusTarget;
  });

  const forgetSaveButtonFocus = useCallback(() => {
    focusWasOnSaveButtonRef.current = false;
    stopWatchingForMoveOnRef.current?.();
    stopWatchingForMoveOnRef.current = null;
  }, []);

  const noteSaveButtonActivation = useCallback(() => {
    forgetSaveButtonFocus();
    const saveButton = saveButtonRef.current;
    if (!saveButton || document.activeElement !== saveButton) return;
    focusWasOnSaveButtonRef.current = true;
    // A blur with no new focus target is the button being disabled or removed, not the person
    // moving on; only focus landing elsewhere counts.
    const forgetOnFocusMovedElsewhere = (event: FocusEvent) => {
      if (event.relatedTarget) forgetSaveButtonFocus();
    };
    saveButton.addEventListener('blur', forgetOnFocusMovedElsewhere);
    document.addEventListener('keydown', forgetSaveButtonFocus, true);
    document.addEventListener('pointerdown', forgetSaveButtonFocus, true);
    stopWatchingForMoveOnRef.current = () => {
      saveButton.removeEventListener('blur', forgetOnFocusMovedElsewhere);
      document.removeEventListener('keydown', forgetSaveButtonFocus, true);
      document.removeEventListener('pointerdown', forgetSaveButtonFocus, true);
    };
  }, [forgetSaveButtonFocus, saveButtonRef]);

  useEffect(() => forgetSaveButtonFocus, [forgetSaveButtonFocus]);

  useLayoutEffect(() => {
    if (shown || !focusWasOnSaveButtonRef.current) return;
    forgetSaveButtonFocus();
    const active = document.activeElement;
    if (active && active !== document.body) return;
    fallbackFocusTargetRef.current()?.focus({ preventScroll: true });
  }, [forgetSaveButtonFocus, shown]);

  return noteSaveButtonActivation;
}
