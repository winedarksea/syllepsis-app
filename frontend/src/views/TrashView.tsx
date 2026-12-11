// Trash — soft-deleted notes awaiting permanent purge. Deleted notes wait here for the
// configured deletion delay before being removed; each can be restored until then. Sweep now
// purges everything already past its purge date; Delete immediately purges the whole trash.

import { useCallback, useEffect, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { PageHeader } from '../components/PageHeader';
import { useMergePreviewDraftStore } from './duplicates/mergePreviewDraftStore';
import type { PendingDeletion, TrashPurgeOutcome } from '../types';
import './TrashView.css';

function daysUntil(iso: string): string {
  const ms = new Date(iso).getTime() - Date.now();
  const days = Math.ceil(ms / 86_400_000);
  if (days <= 0) return 'due now';
  return days === 1 ? 'in 1 day' : `in ${days} days`;
}

function plural(count: number, noun: string): string {
  return `${count} ${noun}${count !== 1 ? 's' : ''}`;
}

/** Lock-mode notes trashed within the confirmation delay are skipped, not errors; say so. */
function purgeNotice(verb: string, outcome: TrashPurgeOutcome): string {
  const skipped = outcome.skipped_awaiting_confirmation_delay.length;
  const keptBack = skipped > 0
    ? ` ${plural(skipped, 'locked note')} kept until the confirmation delay passes.`
    : '';
  const unreadable = outcome.unreadable_note_file_count ?? 0;
  const unreadableNotice = unreadable > 0
    ? ` ${plural(unreadable, 'note file')} could not be read and ${unreadable !== 1 ? 'were' : 'was'} left alone.`
    : '';
  return `${verb} ${plural(outcome.purged.length, 'note')}.${keptBack}${unreadableNotice}`;
}

/** Purged notes are gone for good: drop any saved merge draft holding their text. */
function noticeAfterPurge(verb: string, outcome: TrashPurgeOutcome): string {
  useMergePreviewDraftStore.getState().clearPendingMergePreviewsInvolvingNotes(outcome.purged);
  return purgeNotice(verb, outcome);
}

export function TrashView() {
  const { openEditor } = useStore();
  const [pending, setPending] = useState<PendingDeletion[] | null>(null);
  const [delayDays, setDelayDays] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmDeleteAll, setConfirmDeleteAll] = useState(false);

  const load = useCallback(() => {
    api.policyOverview().then((p) => setPending(p.pending_deletion)).catch((e) => setError(String(e)));
    api.getBookConfig().then((c) => setDelayDays(c.cleanup.deletion_delay_days)).catch(() => undefined);
  }, []);

  useEffect(() => { load(); }, [load]);

  const act = useCallback(async (fn: () => Promise<unknown>, message?: string) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      if (message) setNotice(message);
      load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [load]);

  if (error && !pending) return <div className="tv-state tv-error">{error}</div>;
  if (!pending) return <div className="tv-state">Loading trash…</div>;

  return (
    <div className="tv-root">
      <PageHeader title="Trash">
        <button className="tv-btn" disabled={busy || pending.length === 0}
          onClick={() => act(async () => { setNotice(noticeAfterPurge('Swept', await api.purgeExpired())); })}>
          Sweep now
        </button>
        {confirmDeleteAll ? (
          <span className="tv-confirm-inline">
            Delete all {pending.length} now?{' '}
            <button className="tv-btn tv-btn--danger" disabled={busy}
              onClick={() => act(async () => { const outcome = await api.purgeAllTrash(); setConfirmDeleteAll(false); setNotice(noticeAfterPurge('Permanently deleted', outcome)); })}>
              Confirm
            </button>
            {' '}
            <button className="tv-btn" disabled={busy} onClick={() => setConfirmDeleteAll(false)}>Cancel</button>
          </span>
        ) : (
          <button className="tv-btn tv-btn--danger" disabled={busy || pending.length === 0} onClick={() => setConfirmDeleteAll(true)}>
            Delete immediately
          </button>
        )}
      </PageHeader>

      {notice && <div className="tv-notice" onClick={() => setNotice(null)}>{notice}</div>}
      {error && <div className="tv-state tv-error">{error}</div>}

      {pending.length === 0 ? (
        <div className="tv-state tv-empty">
          <p>Trash is empty.</p>
          <p>
            Deleted notes wait here
            {delayDays != null ? ` for ${delayDays} day${delayDays !== 1 ? 's' : ''}` : ''}
            {' '}before being removed.
          </p>
        </div>
      ) : (
        <section className="tv-list">
          <p className="tv-hint">Marked for deletion; permanently removed after the delay. Restore to cancel.</p>
          {pending.map((p) => (
            <div key={p.id} className="tv-row">
              <button className="tv-name" onClick={() => openEditor(p.id)}>{p.title || '(untitled)'}</button>
              <span className="tv-meta">purges {daysUntil(p.purge_at)}</span>
              <button className="tv-undo" disabled={busy} onClick={() => act(async () => {
                const restored = await api.restoreNote(p.id);
                setNotice(restored.restore_notice ? `Restored. ${restored.restore_notice}` : 'Restored.');
              })}>Restore</button>
            </div>
          ))}
        </section>
      )}
    </div>
  );
}
