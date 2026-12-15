// Privacy accordion section of MetaPanel: the hidden / no-search / no-publish capability chips
// (edited like any other field) and the PIN-lock toggle, which the server applies immediately.

import { useState } from 'react';
import { api } from '../lib/api';
import { humanize } from '../lib/utils';
import { usePinLockStore } from '../lib/pinLock';
import { useMergePreviewDraftStore } from '../views/duplicates/mergePreviewDraftStore';
import { confirmLockDeletesQuestions } from '../views/open-questions/confirmLockDeletesQuestions';
import { dropQuestionDraftsAboutNote } from '../views/open-questions/questionDrafts';
import { SectionHead } from './MetaPanelParts';
import type { NoteDto } from '../types';

interface MetaPrivacySectionProps {
  note: NoteDto;
  isOpen: boolean;
  onToggle: () => void;
  patchMeta: (partial: Partial<NoteDto['metadata']>) => void;
  onPersistedChange: (persisted: NoteDto) => void;
  saveBeforeLockChange: () => Promise<boolean>;
}

export function MetaPrivacySection({
  note, isOpen, onToggle, patchMeta, onPersistedChange, saveBeforeLockChange,
}: MetaPrivacySectionProps) {
  const [pinLockError, setPinLockError] = useState<string | null>(null);
  const [pinLockBusy, setPinLockBusy] = useState(false);

  const { hidden: lcHidden, exclude_from_search: lcNoSearch, exclude_from_publish: lcNoPublish } =
    note.metadata.lifecycle ?? {};
  const privacyCount = [lcHidden, lcNoSearch, lcNoPublish].filter(Boolean).length;
  const allPrivate = privacyCount === 3;
  const somePrivate = privacyCount > 0 && !allPrivate;

  // PIN-locked notes (privacy-security.md "PIN-Locked Notes"): a separate toggle, not part of the
  // "Private" preset. Text notes only in phase 1; needs a book PIN configured first.
  const pinLockStatus = usePinLockStore((s) => s.status);
  const requestUnlock = usePinLockStore((s) => s.requestUnlock);
  const supportsPinLock = !['picture', 'drawing', 'table'].includes(note.type);
  const pinLockDisabledReason = !pinLockStatus?.configured
    ? 'Set a PIN in Settings first'
    : !supportsPinLock
      ? `${humanize(note.type)} notes can't be PIN-locked yet`
      : undefined;

  const togglePinLock = async () => {
    if (pinLockDisabledReason) {
      setPinLockError(pinLockDisabledReason);
      return;
    }
    setPinLockError(null);
    setPinLockBusy(true);
    try {
      // Asked first, so the save below still covers whatever is in the editor when the lock happens.
      if (!note.pin_locked && !(await confirmLockDeletesQuestions(note.id))) return;
      // Locking encrypts the stored body, so the editor's unsaved text must be on disk first.
      if (!(await saveBeforeLockChange())) {
        setPinLockError('Your unsaved changes could not be saved, so the PIN lock was not changed.');
        return;
      }
      if (!usePinLockStore.getState().status?.unlocked) {
        const unlocked = await requestUnlock();
        if (!unlocked) return;
      }
      const updated = await api.setNotePinLocked(note.id, !note.pin_locked);
      // A saved merge draft or half-typed question holds this note's plaintext; once locked it must
      // not outlive the lock.
      if (updated.pin_locked) {
        useMergePreviewDraftStore.getState().clearPendingMergePreviewsInvolvingNotes([note.id]);
        dropQuestionDraftsAboutNote(note.id);
      }
      onPersistedChange(updated);
    } catch (error) {
      setPinLockError(String(error));
    } finally {
      setPinLockBusy(false);
    }
  };

  return (
    <section className="meta-section">
      <SectionHead
        icon="lock"
        label="Privacy"
        isOpen={isOpen}
        summary={privacyCount > 0 ? `${privacyCount} cap${privacyCount !== 1 ? 's' : ''} set` : undefined}
        onToggle={onToggle}
      />
      {isOpen && (
        <div className="dp-section-body">
          <div className="meta-row">
            <button
              className={`dp-privacy-chip dp-privacy-preset${allPrivate ? ' dp-privacy-chip--on' : somePrivate ? ' dp-privacy-chip--partial' : ''}`}
              onClick={() => patchMeta({
                lifecycle: {
                  ...note.metadata.lifecycle,
                  hidden: !allPrivate,
                  exclude_from_search: !allPrivate,
                  exclude_from_publish: !allPrivate,
                },
              })}
              title="Set all three — hidden, no search, no publish"
            >
              Private
            </button>
            <button
              className={`dp-privacy-chip${lcHidden ? ' dp-privacy-chip--on' : ''}`}
              onClick={() => patchMeta({ lifecycle: { ...note.metadata.lifecycle, hidden: !lcHidden } })}
              title="Not shown in default views or exports"
            >
              Hidden
            </button>
            <button
              className={`dp-privacy-chip${lcNoSearch ? ' dp-privacy-chip--on' : ''}`}
              onClick={() => patchMeta({
                lifecycle: { ...note.metadata.lifecycle, exclude_from_search: !lcNoSearch },
              })}
              title="Excluded from search and AI retrieval"
            >
              No search
            </button>
            <button
              className={`dp-privacy-chip${lcNoPublish ? ' dp-privacy-chip--on' : ''}`}
              onClick={() => patchMeta({
                lifecycle: { ...note.metadata.lifecycle, exclude_from_publish: !lcNoPublish },
              })}
              title="Withheld from the published site (gitignored)"
            >
              No publish
            </button>
            <button
              className={`dp-privacy-chip${note.pin_locked ? ' dp-privacy-chip--on' : ''}${pinLockDisabledReason ? ' dp-privacy-chip--disabled' : ''}`}
              onClick={() => void togglePinLock()}
              disabled={pinLockBusy}
              title={pinLockDisabledReason ?? 'Summary/body are encrypted until the book is unlocked with its PIN'}
            >
              Locked (PIN)
            </button>
          </div>
          {pinLockError && <div className="dp-lock-error" role="alert">{pinLockError}</div>}
        </div>
      )}
    </section>
  );
}
