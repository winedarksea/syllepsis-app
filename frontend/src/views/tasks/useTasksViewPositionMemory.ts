// Puts the Tasks view back where it was left: each pane's scroll offset and focus on the card
// last opened.
//
// Offsets go to the store once scrolling pauses (see tasksStoreSlice for why not per event) and are flushed when a pane detaches. A pane reads its offset from the store when it
// attaches, not at render: on a remount in one commit (the external-change key), React detaches
// the old panes before it attaches the new ones, so the new view sees the latest offsets.

import { useCallback, useLayoutEffect, useRef, useState } from 'react';
import { useStore } from '../../lib/store';

/** Pause in scrolling after which the offsets are written to the store. Waiting for a pause
 * keeps a fling from re-rendering every whole-store reader (Workspace among them) several times. */
export const TASKS_SCROLL_SAVE_DELAY_MS = 300;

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

function currentBookPath(): string | null {
  return useStore.getState().book?.path ?? null;
}

function applyScrollTop(element: HTMLElement, scrollTop: number) {
  element.scrollTop = scrollTop;
  // Cards may lay out a frame later, which can clamp the first write; apply it again then.
  requestAnimationFrame(() => { element.scrollTop = scrollTop; });
}

/**
 * `shownPanesKey` changes whenever a pane that was hidden (a phone board column) may be shown
 * again. Hidden panes are `display: none`, which drops their scroll offset, so every attached pane
 * gets its offset back on each change.
 */
export function useTasksViewPositionMemory(tasksShown: boolean, shownPanesKey: string) {
  // The book this view belongs to. Book switches reset the store before this view unmounts; a
  // write after that would land in the next book's slice.
  const [bookPathOnMount] = useState(currentBookPath);
  const [focusedTaskIdOnMount] = useState(() => useStore.getState().tasksViewPosition.focusedTaskId);
  const latestScrollTopByPaneRef = useRef<Record<string, number>>({});
  const unsavedScrollTopByPaneRef = useRef<Record<string, number>>({});
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const attachedPanesRef = useRef(new Map<string, AttachedPane>());
  // One stable callback ref per pane: a new function each render would detach and re-attach the
  // pane on every render and re-apply the old offset over the user's scrolling.
  const paneRefCallbacksRef = useRef(new Map<string, (element: HTMLElement | null) => void>());
  const rootRef = useRef<HTMLDivElement | null>(null);

  const writePositionForThisBook = useCallback((write: () => void) => {
    if (currentBookPath() === bookPathOnMount) write();
  }, [bookPathOnMount]);

  const saveScrollOffsetsNow = useCallback(() => {
    if (saveTimerRef.current !== null) clearTimeout(saveTimerRef.current);
    saveTimerRef.current = null;
    const unsaved = unsavedScrollTopByPaneRef.current;
    if (Object.keys(unsaved).length === 0) return;
    unsavedScrollTopByPaneRef.current = {};
    writePositionForThisBook(() => {
      const { tasksViewPosition, setTasksViewPosition } = useStore.getState();
      setTasksViewPosition({ scrollTopByPane: { ...tasksViewPosition.scrollTopByPane, ...unsaved } });
    });
  }, [writePositionForThisBook]);

  const savedScrollTopFor = useCallback((paneId: string): number => {
    const latest = latestScrollTopByPaneRef.current[paneId];
    if (latest !== undefined) return latest;
    if (currentBookPath() !== bookPathOnMount) return 0;
    return useStore.getState().tasksViewPosition.scrollTopByPane[paneId] ?? 0;
  }, [bookPathOnMount]);

  const attachPane = useCallback((paneId: string) => {
    const existing = paneRefCallbacksRef.current.get(paneId);
    if (existing) return existing;
    const callback = (element: HTMLElement | null) => {
      const previous = attachedPanesRef.current.get(paneId);
      previous?.element.removeEventListener('scroll', previous.onScroll);
      attachedPanesRef.current.delete(paneId);
      if (!element) {
        saveScrollOffsetsNow();
        return;
      }
      const onScroll = () => {
        latestScrollTopByPaneRef.current[paneId] = element.scrollTop;
        unsavedScrollTopByPaneRef.current[paneId] = element.scrollTop;
        if (saveTimerRef.current !== null) clearTimeout(saveTimerRef.current);
        saveTimerRef.current = setTimeout(saveScrollOffsetsNow, TASKS_SCROLL_SAVE_DELAY_MS);
      };
      element.addEventListener('scroll', onScroll, { passive: true });
      attachedPanesRef.current.set(paneId, { element, onScroll });
      // Every attach, not once per mount: switching List and Board re-creates the panes.
      const savedScrollTop = savedScrollTopFor(paneId);
      if (savedScrollTop > 0) applyScrollTop(element, savedScrollTop);
    };
    paneRefCallbacksRef.current.set(paneId, callback);
    return callback;
  }, [saveScrollOffsetsNow, savedScrollTopFor]);

  useLayoutEffect(() => {
    for (const [paneId, pane] of attachedPanesRef.current) {
      const savedScrollTop = savedScrollTopFor(paneId);
      if (savedScrollTop > 0 && pane.element.scrollTop !== savedScrollTop) applyScrollTop(pane.element, savedScrollTop);
    }
  }, [shownPanesKey, savedScrollTopFor]);

  // Focus goes back to the opened card only on the return from that note. The id is consumed so
  // a later remount (an external change re-keys the view) does not pull focus from where the
  // user is now.
  const focusRestoredRef = useRef(false);
  useLayoutEffect(() => {
    if (!tasksShown || focusRestoredRef.current || !focusedTaskIdOnMount) return;
    focusRestoredRef.current = true;
    focusTaskElement(rootRef.current, focusedTaskIdOnMount);
    writePositionForThisBook(() => useStore.getState().setTasksViewPosition({ focusedTaskId: null }));
  }, [tasksShown, focusedTaskIdOnMount, writePositionForThisBook]);

  useLayoutEffect(() => saveScrollOffsetsNow, [saveScrollOffsetsNow]);

  return { rootRef, attachPane };
}
