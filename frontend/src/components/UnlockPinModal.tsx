// Shared unlock prompt for PIN-locked notes (privacy-security.md "PIN-Locked Notes"). Rendered
// once near the app root; opened via `usePinLockStore().requestUnlock()` from any call site
// (editor, packs export, settings) that hit a `pin_required`/"book is locked" error.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../lib/api';
import { notesRecoveredFromStaleBaseNotice, usePinLockStore } from '../lib/pinLock';
import { useStore } from '../lib/store';
import { useWorkspaceNoticeStore } from '../workspaceNoticeStore';
import { passBiometricGateIfAvailable } from '../lib/biometric';
import { Dialog } from './Dialog';
import './UnlockPinModal.css';

// The gate also fails when biometrics are unavailable (no sensor, not enrolled, lockout), so the
// message points at the PIN rather than only reporting a failed prompt.
const DEVICE_UNLOCK_FAILED_MESSAGE = 'Device unlock did not pass or is unavailable on this device. Enter your PIN instead.';

export function UnlockPinModal() {
  const modalOpen = usePinLockStore((s) => s.modalOpen);
  const status = usePinLockStore((s) => s.status);
  const resolveModal = usePinLockStore((s) => s.resolveModal);
  const refresh = usePinLockStore((s) => s.refresh);
  const bookPath = useStore((s) => s.book?.path ?? null);
  const showWorkspaceNotice = useWorkspaceNoticeStore((s) => s.showWorkspaceNotice);

  const [pin, setPin] = useState('');
  const [remember, setRemember] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const pinInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!modalOpen) {
      setPin('');
      setRemember(false);
      setError(null);
      setBusy(false);
    }
  }, [modalOpen]);

  const submit = useCallback(async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pin) return;
    setBusy(true);
    setError(null);
    try {
      const unlocked = await api.unlockBook(pin, remember);
      await refresh();
      resolveModal(true);
      // The modal closes on success, so the report goes to the workspace banner. Non-empty only
      // when this unlock finished an interrupted PIN change that hit an unreadable note.
      const recoveredCount = unlocked.notes_recovered_from_stale_base.length;
      if (recoveredCount > 0 && bookPath) {
        showWorkspaceNotice(bookPath, `Finished an interrupted PIN change. ${notesRecoveredFromStaleBaseNotice(recoveredCount)}`);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [pin, remember, refresh, resolveModal, bookPath, showWorkspaceNotice]);

  const useDeviceUnlock = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const passed = await passBiometricGateIfAvailable('Unlock this book');
      if (!passed) { setError(DEVICE_UNLOCK_FAILED_MESSAGE); return; }
      await api.unlockBookWithDeviceCredential();
      await refresh();
      resolveModal(true);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [refresh, resolveModal]);

  const cancel = useCallback(() => resolveModal(false), [resolveModal]);

  // Escape cancels like the Cancel button (and, like it, not mid-unlock); a stray tap outside
  // never does, so the prompt a locked note raised cannot vanish unnoticed.
  return (
    <Dialog
      open={modalOpen}
      onClose={cancel}
      dismissible={!busy}
      closeOnBackdropClick={false}
      title="Enter PIN"
      size="sm"
      backdropClassName="upm-backdrop"
      onSubmit={submit}
      initialFocusRef={pinInputRef}
      actions={<>
        <button type="button" className="btn" onClick={cancel} disabled={busy}>Cancel</button>
        {status?.remembered_key_available && (
          <button type="button" className="btn" onClick={useDeviceUnlock} disabled={busy}>
            Use device unlock
          </button>
        )}
        <button type="submit" className="btn btn--primary" disabled={busy || !pin}>
          Unlock
        </button>
      </>}
    >
      <p className="upm-hint">This book is PIN-locked. Enter your PIN to view or edit locked notes.</p>
      {status?.hint && <p className="upm-book-hint">Hint: {status.hint}</p>}

      <input
        ref={pinInputRef}
        type="password"
        inputMode="numeric"
        aria-label="PIN"
        value={pin}
        onChange={(e) => setPin(e.target.value)}
        placeholder="PIN"
        className="upm-input"
      />

      <label className="upm-remember">
        <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
        <span>Remember on this device</span>
      </label>

      {error && <div className="upm-error" role="alert">{error}</div>}
    </Dialog>
  );
}
