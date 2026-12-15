// A task's status control, shared by board cards and list rows: the trigger shows the current
// status (icon and words, never color alone), the menu offers every status as a single choice,
// then finishing with a follow-up (which a fully checked task can use for new work).

import { Icon } from '../../components/Icon';
import { OverflowMenu, type OverflowMenuAnyEntry } from '../../components/OverflowMenu';
import type { NoteStatus, TaskEntry } from '../../types';
import { followUpChoiceLabel } from './taskHandoff';
import { isPlainNoteEntry, TASK_STATUS_CHOICES, TASK_STATUS_ICONS, TASK_STATUS_LABELS, taskDisplayTitle, taskStatusKey } from './taskModel';

const STATUS_ICON_SIZE = 16;

interface TaskStatusMenuProps {
  task: TaskEntry;
  busy: boolean;
  onStatusChange: (status: NoteStatus | null) => void;
  onFinishWithFollowUp: () => void;
}

export function TaskStatusMenu({ task, busy, onStatusChange, onFinishWithFollowUp }: TaskStatusMenuProps) {
  const currentKey = taskStatusKey(task.status);
  const currentLabel = TASK_STATUS_LABELS[currentKey];
  const statusItems: OverflowMenuAnyEntry[] = TASK_STATUS_CHOICES.map((status) => {
    const key = taskStatusKey(status);
    return {
      type: 'radio',
      key,
      label: TASK_STATUS_LABELS[key],
      checked: key === currentKey,
      disabled: busy,
      onSelect: () => {
        if (key !== currentKey) onStatusChange(status);
      },
    };
  });
  const followUpLabel = isPlainNoteEntry(task) ? null : followUpChoiceLabel(task.status, task.handoff);
  const followUpItems: OverflowMenuAnyEntry[] = followUpLabel
    ? [
      { type: 'separator', key: 'before-follow-up' },
      { key: 'follow-up', label: followUpLabel, disabled: busy, onSelect: onFinishWithFollowUp },
    ]
    : [];
  return (
    <OverflowMenu
      className="task-status-menu"
      triggerClassName={`btn btn--ghost btn--sm task-status-trigger task-status-trigger--${currentKey}`}
      triggerAriaLabel={`Status: ${currentLabel}. Change status of ${taskDisplayTitle(task)}`}
      triggerTitle="Change status"
      triggerContent={(
        <>
          <Icon name={TASK_STATUS_ICONS[currentKey]} size={STATUS_ICON_SIZE} />
          <span className="task-status-trigger__label">{currentLabel}</span>
        </>
      )}
      menuAriaLabel="Status"
      items={[...statusItems, ...followUpItems]}
    />
  );
}
