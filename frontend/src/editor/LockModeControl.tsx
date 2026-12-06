// Lifecycle lock selector for MetaPanel. Choosing "No lock" on a locked note asks core to remove
// the lock; with a non-zero `privacy.confirmation_delay_hours` that only records a pending request,
// so this control shows when it takes effect and offers Cancel (or "Finish unlock" once due).

import { useEffect, useState } from 'react';
import { api } from '../lib/api';
import type { LockMode, NoteDto } from '../types';

function formatEffectiveTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

interface LockModeControlProps {
  note: NoteDto;
  onChange: (next: NoteDto) => void;
}

export function LockModeControl({ note, onChange }: LockModeControlProps) {
  const lock = note.metadata.lifecycle?.lock ?? 'none';
  const unlockRequestedAt = note.metadata.lifecycle?.unlock_requested_at;
  const hasPendingUnlock = lock !== 'none' && Boolean(unlockRequestedAt);
  // `undefined` = not loaded yet; `null` = the request can never take effect (delay out of range).
  const [unlockEffectiveAt, setUnlockEffectiveAt] = useState<string | null | undefined>(undefined);
  const [lockError, setLockError] = useState<string | null>(null);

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

  const runLockAction = (action: () => Promise<NoteDto>) => {
    setLockError(null);
    action()
      .then((updated) => onChange(updated))
      .catch((error: unknown) => setLockError(String(error)));
  };

  const unlockIsDue = typeof unlockEffectiveAt === 'string'
    && new Date(unlockEffectiveAt).getTime() <= Date.now();

  return (
    <div className="dp-lock-control">
      <select
        className="dp-lock-select"
        aria-label="Lock mode"
        value={lock}
        onChange={(e) => runLockAction(() => api.setNoteLock(note.id, e.target.value as LockMode))}
      >
        <option value="none">No lock</option>
        <option value="unlock_delay">Unlock delay (24 h)</option>
        <option value="fact_check_gate">Fact-check gate</option>
      </select>
      {hasPendingUnlock && (
        <div className="dp-lock-pending" role="status">
          {unlockIsDue ? (
            <>
              <span>Unlock request is due.</span>
              <button onClick={() => runLockAction(() => api.setNoteLock(note.id, 'none'))}>
                Finish unlock
              </button>
            </>
          ) : (
            <span>
              {typeof unlockEffectiveAt === 'string'
                ? `Unlock requested — takes effect at ${formatEffectiveTime(unlockEffectiveAt)}`
                : 'Unlock requested — waiting for the confirmation delay'}
            </span>
          )}
          <button onClick={() => runLockAction(() => api.cancelNoteUnlockRequest(note.id))}>
            Cancel
          </button>
        </div>
      )}
      {lockError && <div className="dp-lock-error" role="alert">{lockError}</div>}
    </div>
  );
}
