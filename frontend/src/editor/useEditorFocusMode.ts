// Editor Focus mode: the persisted toggle, and hiding the desktop sidebar while it is on.

import { useCallback, useEffect } from 'react';
import { useStore } from '../lib/store';

export function useEditorFocusMode({ onEnterFocusMode }: { onEnterFocusMode: () => void }) {
  const editorFocusMode = useStore((state) => state.editorFocusMode);
  const setEditorFocusMode = useStore((state) => state.setEditorFocusMode);
  const setSidebarOpen = useStore((state) => state.setSidebarOpen);
  const setDesktopSidebarCollapsed = useStore((state) => state.setDesktopSidebarCollapsed);

  const toggleEditorFocusMode = useCallback(() => {
    const enteringFocusMode = !editorFocusMode;
    setEditorFocusMode(enteringFocusMode);
    setSidebarOpen(false);
    if (enteringFocusMode) onEnterFocusMode();
  }, [editorFocusMode, onEnterFocusMode, setEditorFocusMode, setSidebarOpen]);

  // Focus hides the desktop sidebar only while the editor is on screen: Focus persists across
  // launches and the collapse flag is global, so collapse on open and give the sidebar back when
  // the editor closes (or Focus ends), or every other view would inherit a hidden sidebar. The
  // sidebar goes back to how the user left it, not to "expanded". The phone drawer is already
  // closed whenever a note opens, and its toggle must keep working.
  useEffect(() => {
    if (!editorFocusMode) return;
    const sidebarCollapsedBeforeFocus = useStore.getState().desktopSidebarCollapsed;
    setDesktopSidebarCollapsed(true);
    return () => setDesktopSidebarCollapsed(sidebarCollapsedBeforeFocus);
  }, [editorFocusMode, setDesktopSidebarCollapsed]);

  return { editorFocusMode, toggleEditorFocusMode };
}
