// A task's status control, shared by board cards and list rows: the trigger shows the current
// status (icon and words, never color alone), the menu offers every status as a single choice.

import { Icon } from '../../components/Icon';
import { OverflowMenu } from '../../components/OverflowMenu';
import { registerAndroidBackDismissal } from '../../lib/androidBackDismissal';
import type { NoteStatus, TaskEntry } from '../../types';
import { TASK_STATUS_CHOICES, TASK_STATUS_LABELS, taskDisplayTitle, taskStatusKey } from './taskModel';

const STATUS_ICON_SIZE = 16;

const TASK_STATUS_ICONS: Record<NoteStatus | 'none', string> = {
  none: 'radio_button_unchecked',
  open: 'radio_button_unchecked',
  active: 'play_circle',
  needs_clarification: 'help',
  deferred: 'schedule',
  cancelled: 'block',
  done: 'task_alt',
};

interface TaskStatusMenuProps {
  task: TaskEntry;
  busy: boolean;
  onStatusChange: (status: NoteStatus | null) => void;
}

export function TaskStatusMenu({ task, busy, onStatusChange }: TaskStatusMenuProps) {
  const currentKey = taskStatusKey(task.status);
  const currentLabel = TASK_STATUS_LABELS[currentKey];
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
      registerDismissal={registerAndroidBackDismissal}
      items={TASK_STATUS_CHOICES.map((status) => {
        const key = taskStatusKey(status);
        return {
          type: 'radio' as const,
          key,
          label: TASK_STATUS_LABELS[key],
          checked: key === currentKey,
          disabled: busy,
          onSelect: () => {
            if (key !== currentKey) onStatusChange(status);
          },
        };
      })}
    />
  );
}
