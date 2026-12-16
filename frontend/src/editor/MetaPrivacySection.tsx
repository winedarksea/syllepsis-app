// Privacy accordion section of MetaPanel. "Private" is a preset over three independent flags
// (hidden, excluded from search, excluded from publishing), shown beneath it so the writer sees what
// it changes and can set each alone; they are edited like any other field. PIN protection is a
// separate action, which the server applies at once.

import { useId, useState } from 'react';
import { SwitchRow } from '../components/SwitchRow';
import { api } from '../lib/api';
import { humanize } from '../lib/utils';
import { usePinLockStore } from '../lib/pinLock';
import { useMergePreviewDraftStore } from '../views/duplicates/mergePreviewDraftStore';
import { confirmLockDeletesQuestions } from '../views/open-questions/confirmLockDeletesQuestions';
import { dropQuestionDraftsAboutNote } from '../views/open-questions/questionDrafts';
import { SectionHead } from './MetaPanelParts';
import type { NoteDto } from '../types';

const PRIVACY_PRESET_LABELS = { default: 'Default', private: 'Private', custom: 'Custom' } as const;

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

  const privacyPreset = PRIVACY_PRESET_LABELS[allPrivate ? 'private' : somePrivate ? 'custom' : 'default'];
  const patchLifecycle = (partial: Partial<NonNullable<NoteDto['metadata']['lifecycle']>>) =>
    patchMeta({ lifecycle: { ...note.metadata.lifecycle, ...partial } });
  const pinHintId = useId();

  // PIN-locked notes (privacy-security.md "PIN-Locked Notes"): a separate toggle, not part of the
  // "Private" preset. Text notes only in phase 1; needs a book PIN configured first.
  const pinLockStatus = usePinLockStore((s) => s.status);
  const requestUnlock = usePinLockStore((s) => s.requestUnlock);
  const supportsPinLock = !['picture', 'drawing', 'table'].includes(note.type);
  const pinLockDisabledReason = !pinLockStatus?.configured
    ? 'Set a PIN in Settings to protect this note.'
    : !supportsPinLock
      ? `${humanize(note.type)} notes can't be PIN-locked yet.`
      : undefined;

  const togglePinLock = async () => {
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
        label="Privacy"
        isOpen={isOpen}
        summary={note.pin_locked ? `${privacyPreset} · PIN` : privacyPreset}
        onToggle={onToggle}
      />
      {isOpen && (
        <div className="dp-section-body">
          <div className="dp-rows">
            <SwitchRow
              label="Private"
              description="Turns all three options below on or off."
              checked={allPrivate}
              mixed={somePrivate}
              stateText={somePrivate ? PRIVACY_PRESET_LABELS.custom : undefined}
              onChange={() => patchLifecycle({
                hidden: !allPrivate,
                exclude_from_search: !allPrivate,
                exclude_from_publish: !allPrivate,
              })}
            />
            <SwitchRow
              className="dp-privacy-effect"
              label="Hidden"
              description="Left out of lists and exports."
              checked={Boolean(lcHidden)}
              onChange={(hidden) => patchLifecycle({ hidden })}
            />
            <SwitchRow
              className="dp-privacy-effect"
              label="Exclude from search"
              description="Also kept out of AI retrieval."
              checked={Boolean(lcNoSearch)}
              onChange={(exclude) => patchLifecycle({ exclude_from_search: exclude })}
            />
            <SwitchRow
              className="dp-privacy-effect"
              label="Exclude from publishing"
              description="Withheld from the published site."
              checked={Boolean(lcNoPublish)}
              onChange={(exclude) => patchLifecycle({ exclude_from_publish: exclude })}
            />
            <div className="dp-value-row">
              <span className="dp-value-row__text">
                <span>PIN protection · {note.pin_locked ? 'On' : 'Off'}</span>
                <span className="dp-value-row__hint" id={pinHintId}>
                  {pinLockDisabledReason ?? 'Encrypts the summary and body until the PIN is entered.'}
                </span>
              </span>
              <button
                type="button"
                className="btn btn--sm"
                aria-describedby={pinHintId}
                onClick={() => void togglePinLock()}
                disabled={pinLockBusy || pinLockDisabledReason !== undefined}
              >
                {note.pin_locked ? 'Remove PIN lock' : 'Lock with PIN'}
              </button>
            </div>
          </div>
          {pinLockError && <div className="dp-lock-error" role="alert">{pinLockError}</div>}
        </div>
      )}
    </section>
  );
}
