// Shared subscription to a backend (Tauri) event. `listen` resolves asynchronously, so a component
// can unmount before it does; the guard below unlistens in that case instead of leaking the
// listener. Without a Tauri runtime (tests, plain browser) `listen` rejects and nothing is heard.

import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useStore } from './store';

/** Calls `onEvent` with each payload of `eventName` while mounted. The latest `onEvent` is always
 * used, so callers need not memoize it. `subscriptionKey` re-subscribes when it changes; `null`
 * means do not listen. */
export function useBackendEvent<Payload>(
  eventName: string,
  onEvent: (payload: Payload) => void,
  subscriptionKey: string | null = eventName,
) {
  const onEventRef = useRef(onEvent);
  onEventRef.current = onEvent;
  useEffect(() => {
    if (subscriptionKey === null) return;
    let stopListening: (() => void) | null = null;
    let unmounted = false;
    listen<Payload>(eventName, (event) => onEventRef.current(event.payload))
      .then((unlisten) => { if (unmounted) unlisten(); else stopListening = unlisten; })
      .catch(() => {});
    return () => {
      unmounted = true;
      stopListening?.();
    };
  }, [eventName, subscriptionKey]);
}

/** Like [`useBackendEvent`] for events about one book: only events for the currently open book
 * reach `onEvent`, and nothing is heard while no book is open. */
export function useBookEvent<Payload extends { book_root: string }>(
  eventName: string,
  onEvent: (payload: Payload) => void,
) {
  const openBookPath = useStore((s) => s.book?.path ?? null);
  useBackendEvent<Payload>(
    eventName,
    (payload) => { if (payload.book_root === openBookPath) onEvent(payload); },
    openBookPath,
  );
}
