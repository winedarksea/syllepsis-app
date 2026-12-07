// Confirmation for a sync pass refused as a mass deletion (nothing was touched yet). Rendered once in
// the workspace. Delete retries the refused pass with the refusal's fingerprint, so only the exact
// deletion set the user saw is lifted; Keep retries with keep_files; Cancel and Escape do nothing more.

import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { listen } from '@tauri-apps/api/event';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import {
  describeSyncPassFailure,
  routeCloudSyncFinished,
  routeSyncPassRejection,
  useMassDeletionRefusalStore,
  type PendingMassDeletionRefusal,
} from '../lib/massDeletionRefusalStore';
import type { CloudSyncFinished, DeletionOverride, MassDeletionRefusal } from '../types';
import { useModalDialog } from './useModalDialog';
import './MassDeletionDialog.css';

const PROVIDER_LABELS: Record<string, string> = {
  google_drive: 'Google Drive',
  dropbox: 'Dropbox',
  onedrive: 'OneDrive',
  local_folder: 'the sync folder',
};

function pluralFiles(count: number): string {
  return count === 1 ? '1 file' : `${count} files`;
}

/** Where the refused pass would have deleted from, in words: "Dropbox at /Syllepsis/Notes". */
function remoteDescription(refusal: MassDeletionRefusal): string {
  const providerLabel = PROVIDER_LABELS[refusal.provider] ?? refusal.provider;
  return `${providerLabel} at ${refusal.resolved_remote_root}`;
}

function directionSentence(refusal: MassDeletionRefusal): string {
  const count = pluralFiles(refusal.deletion_count);
  return refusal.direction === 'local'
    ? `Delete ${count} from this device`
    : `Delete ${count} from ${remoteDescription(refusal)}`;
}

function reasonSentence(refusal: MassDeletionRefusal): string {
  const side = refusal.direction === 'local' ? 'this device' : remoteDescription(refusal);
  if (refusal.reason === 'opposite_side_empty') {
    return `The other side has no syncable files at all, so this pass would delete everything on ${side}.`;
  }
  return `This pass would delete ${refusal.deletion_count} of the ${refusal.syncable_file_count} syncable files on ${side}, above the configured limit.`;
}

function keepSentence(refusal: MassDeletionRefusal): string {
  return refusal.direction === 'local'
    ? 'Keep uploads them from this device again.'
    : 'Keep downloads them from the remote again.';
}

/** Mounted once per workspace. Keyed by the book path in App, so a book switch unmounts it and
 * discards the pending refusal. */
export function MassDeletionDialog() {
  const pending = useMassDeletionRefusalStore((state) => state.pending);

  useEffect(() => () => useMassDeletionRefusalStore.getState().discardPendingRefusal(), []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    listen<CloudSyncFinished>('cloud-sync-finished', (event) => {
      routeCloudSyncFinished(event.payload, useStore.getState().book?.path ?? null);
    }).then((stop) => {
      if (disposed) { stop(); return; }
      unlisten = stop;
    }).catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  if (!pending) return null;
  // Keyed by fingerprint: a changed deletion set is a new prompt with its own busy and error state.
  return <MassDeletionPrompt key={pending.refusal.refusal_fingerprint} pending={pending} />;
}

function MassDeletionPrompt({ pending }: { pending: PendingMassDeletionRefusal }) {
  const { refusal, target, bookPath } = pending;
  const bookName = useStore((state) => state.book?.name);
  const dialogRef = useRef<HTMLDivElement>(null);
  const [submitting, setSubmitting] = useState<'delete' | 'keep' | null>(null);
  const [retryError, setRetryError] = useState<string | null>(null);

  const close = useCallback(() => useMassDeletionRefusalStore.getState().discardPendingRefusal(), []);
  useModalDialog(dialogRef, close);

  const retry = useCallback(async (override: DeletionOverride, action: 'delete' | 'keep') => {
    setSubmitting(action);
    setRetryError(null);
    try {
      // Cloud passes report their outcome through cloud-sync-finished, so the store may already hold
      // a newer refusal; discardIfCurrent leaves that one alone.
      if (target.kind === 'folder') {
        await api.syncToFolder(target.remotePath, override);
      } else {
        await api.syncManagedCloudNow(target.provider, override);
      }
      useMassDeletionRefusalStore.getState().discardIfCurrent(pending);
    } catch (error) {
      // A refused retry (the set changed) replaces this prompt through the store; anything else is shown here.
      if (!routeSyncPassRejection(error, target, bookPath)) setRetryError(describeSyncPassFailure(error));
    } finally {
      setSubmitting(null);
    }
  }, [bookPath, pending, target]);

  const deleteConfirmed = () => retry({ kind: 'propagate_confirmed_deletions', refusal_fingerprint: refusal.refusal_fingerprint }, 'delete');
  const keepFiles = () => retry({ kind: 'keep_files' }, 'keep');
  const busy = submitting !== null;
  const countLabel = pluralFiles(refusal.deletion_count);

  return createPortal(
    <div className="mdd-backdrop" role="presentation">
      <div
        ref={dialogRef}
        className="mdd-panel"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="mdd-title"
        aria-describedby="mdd-summary"
        tabIndex={-1}
      >
        <h2 id="mdd-title">Confirm deleting {countLabel}</h2>
        <dl className="mdd-facts">
          <dt>Book</dt>
          <dd>{bookName ?? 'Open book'}</dd>
          <dt>Destination</dt>
          <dd>{remoteDescription(refusal)}</dd>
          <dt>Direction</dt>
          <dd>{directionSentence(refusal)}</dd>
        </dl>
        <p id="mdd-summary" className="mdd-reason">{reasonSentence(refusal)}</p>
        <details className="mdd-paths">
          <summary>Show all {refusal.paths.length} paths</summary>
          <ul>
            {refusal.paths.map((path) => <li key={path}>{path}</li>)}
          </ul>
        </details>
        <p className="mdd-hint">Nothing has changed yet. Delete moves the files to the sync trash. {keepSentence(refusal)}</p>
        {retryError && <p className="mdd-error" role="alert">{retryError}</p>}
        <div className="mdd-actions">
          <button type="button" onClick={close}>Cancel</button>
          <button type="button" onClick={keepFiles} disabled={busy}>Keep {countLabel}</button>
          <button type="button" className="mdd-danger" onClick={deleteConfirmed} disabled={busy}>
            Delete {countLabel} (moved to sync trash)
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
