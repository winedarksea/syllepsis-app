// A task row's status control: a sibling of the row's open button (never nested in it), so
// keyboard and touch users reach it directly. Writes only the status (and the dates core derives
// from it) through `set_note_workflow_status`, never the body. Done on a task with unchecked items
// goes through the shared finish flow, which may offer a follow-up.

import { useState } from 'react';
import { Icon } from '../../components/Icon';
import { OverflowMenu, type OverflowMenuRadioItem } from '../../components/OverflowMenu';
import { api } from '../../lib/api';
import { registerAndroidBackDismissal } from '../../lib/androidBackDismissal';
import { localDateString } from '../../lib/localDate';
import { showErrorToast } from '../../lib/toastStore';
import type { NoteDto, NoteStatus } from '../../types';
import { TASK_STATUS_CHOICES, TASK_STATUS_LABELS } from '../tasks/taskModel';
import { useFinishTaskFlow } from '../tasks/useFinishTaskFlow';

const STATUS_TRIGGER_ICON_SIZE_PX = 16;

function noteStatusLabel(status: NoteStatus | null | undefined): string {
  return TASK_STATUS_LABELS[status ?? 'none'];
}

interface NoteboxRowStatusMenuProps {
  note: NoteDto;
  noteTitle: string;
  /** Id of the visible status text, so the row's open button can be described by it. */
  statusTextId: string;
  onStatusChanged: (updated: NoteDto) => void;
  /** Called with the closed original after "Finish and create follow-up". */
  onFinishedWithFollowUp: (original: NoteDto) => void;
}

export function NoteboxRowStatusMenu({
  note, noteTitle, statusTextId, onStatusChanged, onFinishedWithFollowUp,
}: NoteboxRowStatusMenuProps) {
  const [saving, setSaving] = useState(false);
  const currentStatus = note.metadata.status ?? null;
  const currentLabel = noteStatusLabel(currentStatus);

  const writeStatus = async (noteId: string, status: NoteStatus | null) => {
    setSaving(true);
    try {
      onStatusChanged(await api.setNoteWorkflowStatus(noteId, status, localDateString()));
    } catch (error) {
      showErrorToast(error, `Could not set the status of ${noteTitle}`);
    } finally {
      setSaving(false);
    }
  };
  const { requestStatusChange, finishTaskDialog } = useFinishTaskFlow({
    applyStatus: writeStatus,
    onFinishedWithFollowUp: (outcome) => onFinishedWithFollowUp(outcome.original),
  });

  const chooseStatus = async (status: NoteStatus | null) => {
    if (status === currentStatus || saving) return;
    await requestStatusChange({
      noteId: note.id,
      title: noteTitle,
      categories: note.categories,
      // A PIN-locked task (even unlocked) cannot get a follow-up, so Done stays a plain change. A
      // list preview holds only the start of the body: the flow then reads the stored note.
      bodyMarkdown: note.pin_locked ? null : (note.body_is_preview ? undefined : note.body),
    }, status);
  };

  const statusItems: OverflowMenuRadioItem[] = TASK_STATUS_CHOICES.map((status) => ({
    type: 'radio',
    key: status ?? 'none',
    label: noteStatusLabel(status),
    checked: status === currentStatus,
    disabled: saving,
    onSelect: () => { void chooseStatus(status); },
  }));

  return (
    <>
      <OverflowMenu
        items={statusItems}
        className="notebox-row__status"
        triggerClassName="btn btn--ghost btn--sm notebox-row__status-trigger"
        triggerAriaLabel={`Status of ${noteTitle}: ${currentLabel}`}
        triggerContent={(
          <>
            <span id={statusTextId} data-status={currentStatus ?? 'none'}>{currentLabel}</span>
            <Icon name="expand_more" size={STATUS_TRIGGER_ICON_SIZE_PX} />
          </>
        )}
        menuAriaLabel={`Status of ${noteTitle}`}
        align="start"
        registerDismissal={registerAndroidBackDismissal}
      />
      {finishTaskDialog}
    </>
  );
}
