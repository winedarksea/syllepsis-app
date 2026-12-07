// A sync pass refused as a mass deletion, held until the user confirms or keeps the files. Refusals
// arrive two ways (a rejected manual pass, and the `cloud-sync-finished` event of a background
// pass), so they are routed into this one store and the dialog reads from here.
// Every refusal is tied to the book it was raised in: the caller captures the open book before
// invoking the pass, and a refusal that lands after the user switched books is dropped. A refusal
// lists the pass's whole deletion set on both sides; either answer applies only to that exact set.

import { create } from 'zustand';
import type { CloudSyncFinished, MassDeletionRefusal, SyncPassFailure } from '../types';
import { useStore } from './store';

/** The command a confirmation retries, against the destination the refused pass used. */
export type MassDeletionRetryTarget =
  | { kind: 'folder'; remotePath: string }
  | { kind: 'cloud'; provider: string };

export interface PendingMassDeletionRefusal {
  refusal: MassDeletionRefusal;
  target: MassDeletionRetryTarget;
  bookPath: string | null;
}

interface MassDeletionRefusalState {
  pending: PendingMassDeletionRefusal | null;
  /** Stores the refusal unless `bookPath` is no longer the open book. Returns whether it was stored. */
  openRefusal: (refusal: MassDeletionRefusal, target: MassDeletionRetryTarget, bookPath: string | null) => boolean;
  discardPendingRefusal: () => void;
  /** Clears `pending` only if the stored refusal is still the same one (same fingerprint, book and
   * provider), so a newer refusal that replaced it stays. Compared by value: the same refusal can
   * arrive again as a new object (a re-sent event, or reopened from Settings). */
  discardIfCurrent: (pending: PendingMassDeletionRefusal) => void;
}

export const useMassDeletionRefusalStore = create<MassDeletionRefusalState>((set, get) => ({
  pending: null,
  openRefusal: (refusal, target, bookPath) => {
    if ((useStore.getState().book?.path ?? null) !== bookPath) return false;
    set({ pending: { refusal, target, bookPath } });
    return true;
  },
  discardPendingRefusal: () => set({ pending: null }),
  discardIfCurrent: (pending) => {
    const current = get().pending;
    if (current && isSameRefusal(current.refusal, pending.refusal)) set({ pending: null });
  },
}));

/** Whether two refusals are the same deletion set for the same book and provider. */
export function isSameRefusal(left: MassDeletionRefusal, right: MassDeletionRefusal): boolean {
  return left.refusal_fingerprint === right.refusal_fingerprint
    && left.book_id === right.book_id
    && left.provider === right.provider;
}

const SYNC_PASS_FAILURE_KINDS = ['message', 'mass_deletion_refused'];

/** The structured rejection of a sync command, or null for any other error value. */
export function syncPassFailureOf(error: unknown): SyncPassFailure | null {
  if (typeof error !== 'object' || error === null || !('kind' in error)) return null;
  const kind = (error as { kind: unknown }).kind;
  return typeof kind === 'string' && SYNC_PASS_FAILURE_KINDS.includes(kind) ? error as SyncPassFailure : null;
}

/** Plain text for a sync command rejection; a refusal has its own dialog, so it gets a short line here. */
export function describeSyncPassFailure(error: unknown): string {
  const failure = syncPassFailureOf(error);
  if (failure?.kind === 'message') return failure.detail;
  if (failure?.kind === 'mass_deletion_refused') return 'Sync paused: confirm or keep the files it would delete.';
  return String(error);
}

/** Routes a rejected sync command. Returns true when the rejection was a mass-deletion refusal (stored,
 * or dropped because the book changed), so the caller must not also show it as an error. */
export function routeSyncPassRejection(
  error: unknown,
  target: MassDeletionRetryTarget,
  bookPath: string | null,
): boolean {
  const failure = syncPassFailureOf(error);
  if (failure?.kind !== 'mass_deletion_refused') return false;
  useMassDeletionRefusalStore.getState().openRefusal(failure.detail, target, bookPath);
  return true;
}

/** Whether a `cloud-sync-finished` event is for the notebook open now. A pass that finished for a
 * notebook the user has since closed (or ran with none open) must not touch this book's UI. */
export function cloudSyncFinishedIsForOpenBook(payload: CloudSyncFinished): boolean {
  const openBookId = useStore.getState().book?.book_id ?? null;
  return payload.book_id !== null && payload.book_id === openBookId;
}

/** Applies a finished cloud pass to the pending refusal: a refusal replaces it, and a pass that
 * completed without one supersedes an earlier refusal for the same provider. Events for another
 * notebook are ignored. */
export function routeCloudSyncFinished(payload: CloudSyncFinished, bookPath: string | null): void {
  if (!cloudSyncFinishedIsForOpenBook(payload)) return;
  const store = useMassDeletionRefusalStore.getState();
  if (payload.mass_deletion_refusal) {
    store.openRefusal(payload.mass_deletion_refusal, { kind: 'cloud', provider: payload.provider }, bookPath);
    return;
  }
  const pending = store.pending;
  if (pending?.target.kind === 'cloud' && pending.target.provider === payload.provider) {
    store.discardPendingRefusal();
  }
}
