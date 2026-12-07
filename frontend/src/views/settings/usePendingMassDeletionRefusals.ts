// The open notebook's unanswered mass-deletion refusals, kept by the backend per provider (see
// PendingMassDeletionRefusalBanner for why they are shown persistently).

import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { api } from '../../lib/api';
import { useMassDeletionRefusalStore } from '../../lib/massDeletionRefusalStore';
import type { MassDeletionRefusal } from '../../types';

/** The open notebook's pending refusals, re-read whenever a cloud pass finishes or the dialog's
 * refusal changes (opened, answered, cancelled). `refresh` re-reads on demand (after Forget). */
export function usePendingMassDeletionRefusals(onError: (message: string) => void) {
  const [refusals, setRefusals] = useState<MassDeletionRefusal[]>([]);
  // A ref, so a caller passing a fresh callback each render does not re-subscribe and re-query.
  const onErrorRef = useRef(onError);
  useEffect(() => { onErrorRef.current = onError; }, [onError]);

  const refresh = useCallback(() => {
    api.pendingMassDeletionRefusals().then(setRefusals).catch((error) => onErrorRef.current(String(error)));
  }, []);

  useEffect(() => {
    refresh();
    const unsubscribeFromDialog = useMassDeletionRefusalStore.subscribe((state, previous) => {
      if (state.pending !== previous.pending) refresh();
    });
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen('cloud-sync-finished', refresh).then((stop) => {
      if (disposed) { stop(); return; }
      unlisten = stop;
    }).catch((error) => onErrorRef.current(String(error)));
    return () => {
      disposed = true;
      unsubscribeFromDialog();
      unlisten?.();
    };
  }, [refresh]);

  return { refusals, refresh };
}
