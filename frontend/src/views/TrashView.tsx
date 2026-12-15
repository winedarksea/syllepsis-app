// Trash — soft-deleted notes awaiting permanent purge. Deleted notes wait here for the
// configured deletion delay before being removed; each can be restored until then. Sweep now
// purges everything already past its purge date; Delete immediately purges the whole trash.

import { useCallback, useEffect, useState } from 'react';
import { api } from '../lib/api';
import { useStore } from '../lib/store';
import { PageHeader } from '../components/PageHeader';
import { EmptyState } from '../components/EmptyState';
import { formatListDate } from '../lib/formatDate';
import { useMergePreviewDraftStore } from './duplicates/mergePreviewDraftStore';
import { dropQuestionDraftsAboutNote } from './open-questions/questionDrafts';
import type { PendingDeletion, TrashPurgeOutcome } from '../types';
import './TrashView.css';

const MILLISECONDS_PER_DAY = 86_400_000;

function purgeLabel(iso: string): string {
  const ms = new Date(iso).getTime() - Date.now();
  const days = Math.ceil(ms / MILLISECONDS_PER_DAY);
  if (days <= 0) return 'Purge due now';
  return days === 1 ? 'Purges in 1 day' : `Purges in ${days} days`;
}

function plural(count: number, noun: string): string {
  return `${count} ${noun}${count !== 1 ? 's' : ''}`;
}

/**
 * Lock-mode notes trashed within the confirmation delay are skipped, not errors; say so. A
 * rejected deletion delay (hand-edited config) refused the delay-based purge, so name the reason
 * rather than let "Purged 0 notes" pass for an empty sweep.
 */
function purgeNotice(verb: string, outcome: TrashPurgeOutcome): string {
  const skipped = outcome.skipped_awaiting_confirmation_delay.length;
  const keptBack = skipped > 0
    ? ` ${plural(skipped, 'locked note')} kept until the confirmation delay passes.`
    : '';
  const unreadable = outcome.unreadable_note_file_count ?? 0;
  const unreadableNotice = unreadable > 0
    ? ` ${plural(unreadable, 'note file')} could not be read and ${unreadable !== 1 ? 'were' : 'was'} left alone.`
    : '';
  const delayRejectedNotice = outcome.deletion_delay_rejected
    ? ` Delay-based purge skipped: ${outcome.deletion_delay_rejected}`
    : '';
  return `${verb} ${plural(outcome.purged.length, 'note')}.${keptBack}${unreadableNotice}${delayRejectedNotice}`;
}

/** Purged notes are gone for good: drop saved merge drafts and question drafts holding their text. */
function noticeAfterPurge(verb: string, outcome: TrashPurgeOutcome): string {
  useMergePreviewDraftStore.getState().clearPendingMergePreviewsInvolvingNotes(outcome.purged);
  outcome.purged.forEach(dropQuestionDraftsAboutNote);
  return purgeNotice(verb, outcome);
}

/** Purge countdown, then the date the note was deleted in the shared trailing date slot. */
function TrashRowMetaLine({ pendingDeletion }: { pendingDeletion: PendingDeletion }) {
  const deletedOn = formatListDate(pendingDeletion.marked_at);
  return (
    <span className="list-row__meta-line">
      <span>{purgeLabel(pendingDeletion.purge_at)}</span>
      {deletedOn && (
        <time className="list-row__date" dateTime={pendingDeletion.marked_at} aria-label={`Deleted ${deletedOn}`}>
          {deletedOn}
        </time>
      )}
    </span>
  );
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
        <button className="btn" disabled={busy || pending.length === 0}
          onClick={() => act(async () => { setNotice(noticeAfterPurge('Swept', await api.purgeExpired())); })}>
          Sweep now
        </button>
        {confirmDeleteAll ? (
          <span className="tv-confirm-inline">
            Delete all {pending.length} now?{' '}
            <button className="btn btn--danger" disabled={busy}
              onClick={() => act(async () => { const outcome = await api.purgeAllTrash(); setConfirmDeleteAll(false); setNotice(noticeAfterPurge('Permanently deleted', outcome)); })}>
              Confirm
            </button>
            {' '}
            <button className="btn" disabled={busy} onClick={() => setConfirmDeleteAll(false)}>Cancel</button>
          </span>
        ) : (
          <button className="btn btn--danger tv-delete-all" disabled={busy || pending.length === 0} onClick={() => setConfirmDeleteAll(true)}>
            Delete immediately
          </button>
        )}
      </PageHeader>

      {notice && <div className="tv-notice" onClick={() => setNotice(null)}>{notice}</div>}
      {error && <div className="tv-state tv-error">{error}</div>}

      {pending.length === 0 ? (
        <EmptyState
          title="Trash is empty"
          description={`Deleted notes wait here${delayDays != null ? ` for ${plural(delayDays, 'day')}` : ''} before being removed, and can be restored until then.`}
        />
      ) : (
        <section className="tv-list list-row-column">
          <p className="tv-hint">Marked for deletion; permanently removed after the delay. Restore to cancel.</p>
          <ul className="tv-rows">
            {pending.map((p) => (
              <li key={p.id} className="list-row tv-row">
                <button type="button" className="list-row__body" onClick={() => openEditor(p.id)}>
                  <span className="list-row__heading">
                    <span className="list-row__title">{p.title || '(untitled)'}</span>
                  </span>
                  <TrashRowMetaLine pendingDeletion={p} />
                </button>
                <button type="button" className="btn btn--sm tv-undo" disabled={busy} onClick={() => act(async () => {
                  const restored = await api.restoreNote(p.id);
                  setNotice(restored.restore_notice ? `Restored. ${restored.restore_notice}` : 'Restored.');
                })}>Restore</button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
