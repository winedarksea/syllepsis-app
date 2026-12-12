// Autosave scheduling: save a pause after the last edit, and at once when the window loses focus
// or the page is hidden (the app may be killed in the background before the timer fires).

import { useEffect, type RefObject } from 'react';
import { AUTOSAVE_DELAY_AFTER_LAST_EDIT_MS } from './editorTimings';

export function useEditorAutosave({
  dirty,
  editRevision,
  dirtyRef,
  saveRef,
}: {
  dirty: boolean;
  /** Bumped per edit, so each edit restarts the pause. */
  editRevision: number;
  dirtyRef: RefObject<boolean>;
  saveRef: RefObject<() => Promise<boolean>>;
}) {
  useEffect(() => {
    if (!dirty) return;
    const timer = setTimeout(() => { void saveRef.current(); }, AUTOSAVE_DELAY_AFTER_LAST_EDIT_MS);
    return () => clearTimeout(timer);
  }, [editRevision, dirty, saveRef]);

  useEffect(() => {
    const flush = () => { if (dirtyRef.current) void saveRef.current(); };
    const onVisibility = () => { if (document.hidden) flush(); };
    window.addEventListener('blur', flush);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      window.removeEventListener('blur', flush);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [dirtyRef, saveRef]);
}
