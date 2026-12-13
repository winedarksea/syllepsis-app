// Puts the Tasks view back where it was left: each pane's scroll offset and focus on the card
// last opened. Offsets are tracked in a ref as they change and written to the store once, at
// unmount (see tasksStoreSlice for why not per scroll event).

import { useCallback, useEffect, useRef, useState } from 'react';
import { useStore } from '../../lib/store';

interface AttachedPane {
  element: HTMLElement;
  onScroll: () => void;
}

/** Focuses the first button inside the card or row for `taskId` (its "open" button). A card in a
 * column the phone is not showing is not rendered visibly, and focusing it is then a no-op. */
function focusTaskElement(root: HTMLElement | null, taskId: string) {
  const taskElement = Array.from(root?.querySelectorAll<HTMLElement>('[data-task-id]') ?? [])
    .find((element) => element.dataset.taskId === taskId);
  taskElement?.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
}

export function useTasksViewPositionMemory(tasksShown: boolean) {
  const [positionOnMount] = useState(() => useStore.getState().tasksViewPosition);
  const scrollTopByPaneRef = useRef<Record<string, number>>({ ...positionOnMount.scrollTopByPane });
  const restoredPanesRef = useRef(new Set<string>());
  const attachedPanesRef = useRef(new Map<string, AttachedPane>());
  // One stable callback ref per pane: a new function each render would detach and re-attach the
  // pane on every render and re-apply the old offset over the user's scrolling.
  const paneRefCallbacksRef = useRef(new Map<string, (element: HTMLElement | null) => void>());
  const rootRef = useRef<HTMLDivElement | null>(null);

  const attachPane = useCallback((paneId: string) => {
    const existing = paneRefCallbacksRef.current.get(paneId);
    if (existing) return existing;
    const callback = (element: HTMLElement | null) => {
      const previous = attachedPanesRef.current.get(paneId);
      previous?.element.removeEventListener('scroll', previous.onScroll);
      attachedPanesRef.current.delete(paneId);
      if (!element) return;
      const onScroll = () => { scrollTopByPaneRef.current[paneId] = element.scrollTop; };
      element.addEventListener('scroll', onScroll, { passive: true });
      attachedPanesRef.current.set(paneId, { element, onScroll });
      if (restoredPanesRef.current.has(paneId)) return;
      restoredPanesRef.current.add(paneId);
      const savedScrollTop = scrollTopByPaneRef.current[paneId] ?? 0;
      if (savedScrollTop === 0) return;
      element.scrollTop = savedScrollTop;
      // Cards may lay out a frame later; apply it again then.
      requestAnimationFrame(() => { element.scrollTop = savedScrollTop; });
    };
    paneRefCallbacksRef.current.set(paneId, callback);
    return callback;
  }, []);

  const focusRestoredRef = useRef(false);
  useEffect(() => {
    if (!tasksShown || focusRestoredRef.current) return;
    focusRestoredRef.current = true;
    if (positionOnMount.focusedTaskId) focusTaskElement(rootRef.current, positionOnMount.focusedTaskId);
  }, [tasksShown, positionOnMount.focusedTaskId]);

  useEffect(() => () => {
    useStore.getState().setTasksViewPosition({ scrollTopByPane: { ...scrollTopByPaneRef.current } });
  }, []);

  return { rootRef, attachPane };
}
