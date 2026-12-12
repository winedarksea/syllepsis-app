// A list view's side of heldListViewStore: read the held copy on mount, track the scroll position,
// put the scroll back, hold the view's state as it unmounts, and mark when items are on screen
// (the device benchmark's "list visible" point).

import { useCallback, useEffect, useRef, useState } from 'react';
import { useStore } from './store';
import { markListViewVisible } from './ipcTiming';
import { holdListView, peekHeldListView, type HeldListViewName, type HeldListViewOnReturn } from './heldListViewStore';
import { currentBookChangeMarks, type BookChangeMarks } from './bookChangeMarks';

interface Options<State> {
  view: HeldListViewName;
  key: string;
  /** The state to hold if the view unmounts now (read on unmount, so pass the latest each render).
   * A function is called at unmount: for state set in the same event that leaves the view (the
   * view unmounts without rendering it), read from refs. */
  snapshot: State | (() => State);
  /** True once items are shown (loaded without error): only then is there anything worth holding. */
  ready: boolean;
}

export interface HeldListViewBinding<State> {
  /** The held copy this mount started from, or null for a fresh load. */
  heldOnMount: HeldListViewOnReturn<State> | null;
  /** Attach to the scrolling list element. */
  attachScrollElement: (element: HTMLElement | null) => void;
  /** Call when a backend read succeeds, with the marks taken before the read started. */
  recordShownStateFreshAsOf: (marks: BookChangeMarks) => void;
}

function readSnapshot<State>(snapshot: State | (() => State)): State {
  return typeof snapshot === 'function' ? (snapshot as () => State)() : snapshot;
}

export function useHeldListView<State>({ view, key, snapshot, ready }: Options<State>): HeldListViewBinding<State> {
  const bookPath = useStore((state) => state.book?.path ?? null);
  const [heldOnMount] = useState(() => peekHeldListView<State>(view, key, bookPath));
  const snapshotRef = useRef(snapshot);
  snapshotRef.current = snapshot;
  const readyRef = useRef(ready);
  readyRef.current = ready;
  const scrollTopRef = useRef(heldOnMount?.scrollTop ?? 0);
  // A held copy is current only as of its own marks until a revalidation succeeds; holding it
  // again with fresh marks would hide a change the revalidation never got to show.
  const shownStateFreshAsOfRef = useRef<BookChangeMarks>(heldOnMount?.marks ?? currentBookChangeMarks());
  const recordShownStateFreshAsOf = useCallback((marks: BookChangeMarks) => {
    shownStateFreshAsOfRef.current = marks;
  }, []);
  const scrollRestoredRef = useRef(heldOnMount === null);

  // Scroll is tracked as it happens: by the time an unmount cleanup runs, the element may already
  // be detached and report 0.
  const scrollElementRef = useRef<HTMLElement | null>(null);
  const onScroll = useCallback(() => {
    if (scrollElementRef.current) scrollTopRef.current = scrollElementRef.current.scrollTop;
  }, []);
  const attachScrollElement = useCallback((element: HTMLElement | null) => {
    scrollElementRef.current?.removeEventListener('scroll', onScroll);
    scrollElementRef.current = element;
    if (!element) return;
    element.addEventListener('scroll', onScroll, { passive: true });
    if (!scrollRestoredRef.current) {
      scrollRestoredRef.current = true;
      const target = scrollTopRef.current;
      element.scrollTop = target;
      // A windowed list may lay out its content a frame later; apply it again then.
      requestAnimationFrame(() => { element.scrollTop = target; });
    }
  }, [onScroll]);

  // Read at unmount: a category switch inside a mounted view must hold under the new key.
  const identityRef = useRef({ view, key, bookPath });
  identityRef.current = { view, key, bookPath };
  useEffect(() => () => {
    const identity = identityRef.current;
    if (readyRef.current && identity.bookPath !== null) {
      holdListView(
        identity.view, identity.key, identity.bookPath, readSnapshot(snapshotRef.current), scrollTopRef.current,
        shownStateFreshAsOfRef.current,
      );
    }
  }, []);

  const markedVisibleRef = useRef(false);
  useEffect(() => {
    if (!ready || markedVisibleRef.current) return;
    markedVisibleRef.current = true;
    markListViewVisible(view);
  }, [ready, view]);

  return { heldOnMount, attachScrollElement, recordShownStateFreshAsOf };
}
