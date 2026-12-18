// A task row's status control: a sibling of the row's open button (never nested in it), so
// keyboard and touch users reach it directly. Writes only the status (and the dates core derives
// from it) through `set_note_workflow_status`, never the body. Done on a task with unchecked items
// goes through the shared finish flow, which may offer a follow-up; the menu's last entry asks for
// one outright, as in Tasks. Reopening a finished task offers Undo, as in Tasks.

import { useState } from 'react';
import { Icon } from '../../components/Icon';
import { OverflowMenu, type OverflowMenuAnyEntry } from '../../components/OverflowMenu';
import { api } from '../../lib/api';
import { localDateString } from '../../lib/localDate';
import { showErrorToast } from '../../lib/toastStore';
import type { NoteDto, NoteStatus } from '../../types';
import { TASK_STATUS_CHOICES, TASK_STATUS_LABELS } from '../tasks/taskModel';
import { followUpChoiceLabel } from '../tasks/taskHandoff';
import { offerUndoIfReopened } from '../tasks/taskReopeningUndo';
import { useFinishTaskFlow, type FinishTaskSubject } from '../tasks/useFinishTaskFlow';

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
    const { dates } = note.metadata;
    const before = {
      noteId, title: noteTitle, status: currentStatus,
      completed: dates.completed?.date ?? null, started: dates.started?.date ?? null,
    };
    setSaving(true);
    try {
      const saved = await api.setNoteWorkflowStatus(noteId, status, localDateString());
      onStatusChanged(saved);
      offerUndoIfReopened(before, saved, onStatusChanged);
    } catch (error) {
      showErrorToast(error, `Could not set the status of ${noteTitle}`);
    } finally {
      setSaving(false);
    }
  };
  const { requestStatusChange, requestFinishWithFollowUp, finishTaskDialog } = useFinishTaskFlow({
    applyStatus: writeStatus,
    onFinishedWithFollowUp: (outcome) => onFinishedWithFollowUp(outcome.original),
  });

  const finishSubject: FinishTaskSubject = {
    noteId: note.id,
    title: noteTitle,
    categories: note.categories,
    alreadyDone: currentStatus === 'done',
    // A PIN-locked task (even unlocked) cannot get a follow-up, so Done stays a plain change. A
    // list preview holds only the start of the body: the flow then reads the stored note.
    bodyMarkdown: note.pin_locked ? null : (note.body_is_preview ? undefined : note.body),
  };
  const chooseStatus = async (status: NoteStatus | null) => {
    if (status === currentStatus || saving) return;
    await requestStatusChange(finishSubject, status);
  };

  const statusItems = TASK_STATUS_CHOICES.map((status): OverflowMenuAnyEntry => ({
    type: 'radio',
    key: status ?? 'none',
    label: noteStatusLabel(status),
    checked: status === currentStatus,
    disabled: saving,
    onSelect: () => { void chooseStatus(status); },
  }));
  const followUpLabel = note.pin_locked
    ? null
    : followUpChoiceLabel(currentStatus, note.metadata.handoff?.handed_off_to?.at(-1));
  const followUpItems: OverflowMenuAnyEntry[] = followUpLabel
    ? [
      { type: 'separator', key: 'before-follow-up' },
      {
        key: 'follow-up', label: followUpLabel, disabled: saving,
        onSelect: () => { void requestFinishWithFollowUp(finishSubject); },
      },
    ]
    : [];

  return (
    <>
      <OverflowMenu
        items={[...statusItems, ...followUpItems]}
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
      />
      {finishTaskDialog}
    </>
  );
}
