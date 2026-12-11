// Confirmation for a sync pass refused as a mass deletion (no planned change was applied). Rendered
// once in the workspace. The refusal lists every deletion the pass planned on both sides, and both
// answers carry its fingerprint, so they apply to exactly the set shown: Delete applies all of it,
// Keep restores all of it. A changed set is refused again; Cancel and Escape do nothing more.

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
import type { CloudSyncFinished, DeletionOverride, MassDeletionRefusal, RefusedDeletionDirection } from '../types';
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

/** Where the refused pass syncs with, in words: "Dropbox at /Syllepsis/Notes". */
function remoteDescription(refusal: MassDeletionRefusal): string {
  const providerLabel = PROVIDER_LABELS[refusal.provider] ?? refusal.provider;
  return `${providerLabel} at ${refusal.resolved_remote_root}`;
}

/** Which side looked suspicious, and why. */
function refusedDirectionSentence(refusal: MassDeletionRefusal, refused: RefusedDeletionDirection): string {
  const remote = remoteDescription(refusal);
  if (refused.reason === 'deletion_set_changed_since_answer') {
    return refused.direction === 'local'
      ? `The files this sync would delete from this device changed since your last answer, so it asks again before removing ${pluralFiles(refusal.local_deletion_count)}.`
      : `The files this sync would delete from ${remote} changed since your last answer, so it asks again before removing ${pluralFiles(refusal.remote_deletion_count)}.`;
  }
  if (refused.direction === 'local') {
    return refused.reason === 'opposite_side_empty'
      ? `Deleting from this device looks wrong: ${remote} has no syncable files at all. An unmounted drive, a signed-out client or a different folder looks like this.`
      : `Deleting from this device looks wrong: it would remove ${refusal.local_deletion_count} of the ${refusal.local_syncable_file_count} syncable files here, more than the configured limit.`;
  }
  return refused.reason === 'opposite_side_empty'
    ? `Deleting from ${remote} looks wrong: this device has no syncable files at all. A moved or emptied notebook folder looks like this.`
    : `Deleting from ${remote} looks wrong: it would remove ${refusal.remote_deletion_count} of the ${refusal.remote_syncable_file_count} syncable files there, more than the configured limit.`;
}

/** One side's planned deletions, collapsed. Rendered only when that side has any. */
function DeletionPathList({ summary, paths }: { summary: string; paths: string[] }) {
  if (paths.length === 0) return null;
  return (
    <details className="mdd-paths">
      <summary>{summary}</summary>
      <ul>
        {paths.map((path) => <li key={path}>{path}</li>)}
      </ul>
    </details>
  );
}

/** Mounted once per workspace. Keyed by the book path in App, so a book switch unmounts it and
 * discards the pending refusal; the next mount re-reads the backend's pending refusals. */
export function MassDeletionDialog() {
  const pending = useMassDeletionRefusalStore((state) => state.pending);

  useEffect(() => () => useMassDeletionRefusalStore.getState().discardPendingRefusal(), []);

  // A pass refused while the book was opening (or one left unanswered from an earlier visit)
  // emitted its event before this listener existed, so the backend's pending record is read once
  // on mount. A refusal that already reached the store is newer and stays.
  useEffect(() => {
    const bookPathAtMount = useStore.getState().book?.path ?? null;
    let disposed = false;
    api.pendingMassDeletionRefusals().then((refusals) => {
      const store = useMassDeletionRefusalStore.getState();
      const firstPending = refusals[0];
      if (disposed || store.pending || !firstPending) return;
      store.openRefusal(firstPending, { kind: 'cloud', provider: firstPending.provider }, bookPathAtMount);
    }).catch((error) => console.warn('reading pending mass-deletion refusals failed', error));
    return () => { disposed = true; };
  }, []);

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

  const fingerprint = refusal.refusal_fingerprint;
  const deleteConfirmed = () => retry({ kind: 'propagate_confirmed_deletions', refusal_fingerprint: fingerprint }, 'delete');
  const keepFiles = () => retry({ kind: 'keep_files', refusal_fingerprint: fingerprint }, 'keep');
  const busy = submitting !== null;
  const countLabel = pluralFiles(refusal.local_deletion_count + refusal.remote_deletion_count);
  const remote = remoteDescription(refusal);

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
          <dt>Syncing with</dt>
          <dd>{remote}</dd>
        </dl>
        <div id="mdd-summary" className="mdd-reason">
          {refusal.refused_directions.map((refused) => (
            <p key={refused.direction}>{refusedDirectionSentence(refusal, refused)}</p>
          ))}
        </div>
        <DeletionPathList
          summary={`${pluralFiles(refusal.local_deletion_count)} would be deleted from this device`}
          paths={refusal.local_deletion_paths}
        />
        <DeletionPathList
          summary={`${pluralFiles(refusal.remote_deletion_count)} would be deleted from ${remote}`}
          paths={refusal.remote_deletion_paths}
        />
        <p className="mdd-hint">
          Nothing has changed yet. Delete applies every deletion listed (files on this device go to the sync
          trash); each deleted note&apos;s sync history (its <code>_crdt</code> sidecar) is removed on both sides
          too. Keep restores every listed file instead: files missing here are downloaded, files missing on
          the remote are uploaded from this device. Either way, the same sync may still move a local note to the
          sync trash when it settles a PIN-lock conflict.
        </p>
        {retryError && <p className="mdd-error" role="alert">{retryError}</p>}
        <div className="mdd-actions">
          <button type="button" onClick={close}>Cancel</button>
          <button type="button" onClick={keepFiles} disabled={busy}>Keep {countLabel}</button>
          <button type="button" className="mdd-danger" onClick={deleteConfirmed} disabled={busy}>
            Delete {countLabel}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
