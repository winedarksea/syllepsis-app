// Lifecycle lock selector for MetaPanel. Choosing a weaker mode (fact-check gate to unlock delay,
// or "None") asks core to lower the lock; with a non-zero `privacy.confirmation_delay_hours`
// that only records a pending request, so this control shows when it takes effect and offers
// Cancel (or "Finish" once due). Choosing a stronger mode applies at once.
// Every lock action first saves the editor's unsaved text: once a note is locked its body only
// changes through proposals, so text typed before the lock would otherwise never be written.

import { useEffect, useState } from 'react';
import { ValueSelectRow } from '../components/ValueRow';
import { api } from '../lib/api';
import { formatDateTime } from '../lib/formatDate';
import { EDITING_LOCK_LABELS } from './metaPanelOptions';
import type { LockMode, NoteDto } from '../types';

interface LockModeControlProps {
  note: NoteDto;
  /** Receives the note as the server saved it. */
  onPersistedChange: (persisted: NoteDto) => void;
  /** Saves the editor's unsaved text; resolves false if that failed. */
  saveBeforeLockChange: () => Promise<boolean>;
}

interface ConfiguredDelays {
  /** `privacy.unlock_delay_hours`: how long a proposal to an unlock-delay note waits. */
  proposalDelayHours: number;
  /** `privacy.confirmation_delay_hours`: how long a request to remove a lock waits. */
  confirmationDelayHours: number;
}

export function LockModeControl({ note, onPersistedChange, saveBeforeLockChange }: LockModeControlProps) {
  const lock = note.metadata.lifecycle?.lock ?? 'none';
  const unlockRequestedAt = note.metadata.lifecycle?.unlock_requested_at;
  const hasPendingUnlock = lock !== 'none' && Boolean(unlockRequestedAt);
  const requestTarget: LockMode = note.metadata.lifecycle?.unlock_request_target ?? 'none';
  const requestLabel = requestTarget === 'none' ? 'Unlock' : 'Change to unlock delay';
  // `undefined` = not loaded yet; `null` = the request can never take effect (delay out of range).
  const [unlockEffectiveAt, setUnlockEffectiveAt] = useState<string | null | undefined>(undefined);
  const [lockError, setLockError] = useState<string | null>(null);
  const [lockBusy, setLockBusy] = useState(false);
  const [configuredDelays, setConfiguredDelays] = useState<ConfiguredDelays | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.policyOverview()
      .then((policy) => {
        if (cancelled) return;
        setConfiguredDelays({
          proposalDelayHours: policy.unlock_delay_hours,
          confirmationDelayHours: policy.confirmation_delay_hours,
        });
      })
      // Without the policy the labels just omit the hour counts.
      .catch(() => {});
    return () => { cancelled = true; };
  }, []);

  useEffect(() => {
    if (!hasPendingUnlock) {
      setUnlockEffectiveAt(undefined);
      return;
    }
    let cancelled = false;
    api.noteUnlockEffectiveAt(note.id)
      .then((effectiveAt) => { if (!cancelled) setUnlockEffectiveAt(effectiveAt); })
      .catch(() => { if (!cancelled) setUnlockEffectiveAt(undefined); });
    return () => { cancelled = true; };
  }, [note.id, hasPendingUnlock, unlockRequestedAt]);

  const runLockAction = async (action: () => Promise<NoteDto>) => {
    setLockError(null);
    setLockBusy(true);
    try {
      if (!(await saveBeforeLockChange())) {
        setLockError('Your unsaved changes could not be saved, so the lock was not changed.');
        return;
      }
      onPersistedChange(await action());
    } catch (error) {
      setLockError(String(error));
    } finally {
      setLockBusy(false);
    }
  };

  const unlockIsDue = typeof unlockEffectiveAt === 'string'
    && new Date(unlockEffectiveAt).getTime() <= Date.now();

  return (
    <div className="dp-lock-control">
      <ValueSelectRow
        label="Editing lock"
        value={lock}
        disabled={lockBusy}
        onChange={(nextLock: LockMode) => void runLockAction(() => api.setNoteLock(note.id, nextLock))}
        options={[
          { value: 'none', label: EDITING_LOCK_LABELS.none },
          {
            value: 'unlock_delay',
            label: configuredDelays
              ? `${EDITING_LOCK_LABELS.unlock_delay} (${configuredDelays.proposalDelayHours} h)`
              : EDITING_LOCK_LABELS.unlock_delay,
          },
          { value: 'fact_check_gate', label: EDITING_LOCK_LABELS.fact_check_gate },
        ]}
      />
      {hasPendingUnlock && (
        <div className="dp-lock-pending" role="status">
          {unlockIsDue ? (
            <>
              <span>{requestLabel} request is due.</span>
              <button type="button" className="btn btn--sm" disabled={lockBusy} onClick={() => void runLockAction(() => api.setNoteLock(note.id, requestTarget))}>
                {requestTarget === 'none' ? 'Finish unlock' : 'Finish change'}
              </button>
            </>
          ) : (
            <span>
              {typeof unlockEffectiveAt === 'string'
                ? `${requestLabel} requested — takes effect at ${formatDateTime(unlockEffectiveAt)}`
                : configuredDelays
                  ? `${requestLabel} requested — waiting for the ${configuredDelays.confirmationDelayHours} h confirmation delay`
                  : `${requestLabel} requested — waiting for the confirmation delay`}
            </span>
          )}
          <button type="button" className="btn btn--sm" disabled={lockBusy} onClick={() => void runLockAction(() => api.cancelNoteUnlockRequest(note.id))}>
            Cancel
          </button>
        </div>
      )}
      {lockError && <div className="dp-lock-error" role="alert">{lockError}</div>}
    </div>
  );
}
