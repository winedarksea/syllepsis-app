// Whether the "Place in book" dialog shows its location picker or leads with the preview, and
// where focus goes. Opening with a suggested target leads with the preview and focuses the
// heading: no text field gets focus, so no soft keyboard covers the answer. "Change location" is
// the one path that focuses the filter on a touch screen. Without a target the picker shows from
// the start, and its filter is focused only on a fine pointer, where there is no soft keyboard.

import { useCallback, useEffect, useRef, useState } from 'react';
import { FINE_POINTER_MEDIA_QUERY } from './placementDialogConfig';

type PendingFocus = 'picker' | 'decision' | null;

function hasFinePointer(): boolean {
  return typeof window !== 'undefined' && !!window.matchMedia?.(FINE_POINTER_MEDIA_QUERY).matches;
}

export function usePlacementLocationDisclosure(opensWithTarget: boolean) {
  const [locationPickerOpen, setLocationPickerOpen] = useState(!opensWithTarget);
  const [focusFilterOnOpen] = useState(() => !opensWithTarget && hasFinePointer());
  const filterInputRef = useRef<HTMLInputElement>(null);
  const kindSelectRef = useRef<HTMLSelectElement>(null);
  const changeLocationButtonRef = useRef<HTMLButtonElement>(null);
  const pendingFocusRef = useRef<PendingFocus>(null);

  // The control that was pressed disappears with the fold; put focus on the new state's first one.
  useEffect(() => {
    const pendingFocus = pendingFocusRef.current;
    pendingFocusRef.current = null;
    if (pendingFocus === 'picker') (filterInputRef.current ?? kindSelectRef.current)?.focus();
    if (pendingFocus === 'decision') changeLocationButtonRef.current?.focus();
  }, [locationPickerOpen]);

  const openLocationPicker = useCallback(() => {
    if (locationPickerOpen) return;
    pendingFocusRef.current = 'picker';
    setLocationPickerOpen(true);
  }, [locationPickerOpen]);

  const confirmLocation = useCallback(() => {
    if (!locationPickerOpen) return;
    pendingFocusRef.current = 'decision';
    setLocationPickerOpen(false);
  }, [locationPickerOpen]);

  return {
    locationPickerOpen,
    openLocationPicker,
    confirmLocation,
    filterInputRef,
    kindSelectRef,
    changeLocationButtonRef,
    /** Dialog props for focus on open. */
    initialFocus: {
      focusTitleOnOpen: opensWithTarget,
      initialFocusRef: focusFilterOnOpen ? filterInputRef : undefined,
    },
  };
}
