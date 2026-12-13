// One board card: drag handle, the title button that opens the note, the status control and one
// meta line. The handle and the status control are siblings of the open button (not inside it),
// so keyboard and touch users can reach each on its own and a status change never opens the note.
// Single-column (phone) board: no handle, since the other columns sit behind tabs that are not drop
// targets. Move (a status sheet) takes the status control's place and the checklist count becomes
// its own button, a sibling as well, because the meta line sits inside the open button.

import { useState } from 'react';
import { Icon } from '../../components/Icon';
import type { NoteStatus, TaskEntry } from '../../types';
import { TaskChecklistSheet } from './TaskChecklistSheet';
import { TaskMetaLine } from './TaskMetaLine';
import { TaskMoveSheet } from './TaskMoveSheet';
import { TaskStatusMenu } from './TaskStatusMenu';
import {
  isPlainNoteEntry, TASK_STATUS_ICONS, TASK_STATUS_LABELS, taskDisplayTitle, taskProgressLabel, taskStatusKey,
} from './taskModel';
import type { TaskCardDragHandlers } from './useTaskBoardDrag';

const DRAG_HANDLE_ICON_SIZE = 18;
const PHONE_ACTION_ICON_SIZE = 16;

type PhoneSheet = 'move' | 'checklist' | null;

interface TaskCardProps {
  task: TaskEntry;
  today: string;
  hiddenCategoryNames: ReadonlySet<string>;
  busy: boolean;
  /** Phone board: Move and checklist buttons instead of the drag handle and status menu. */
  singleColumn: boolean;
  dragHandlers: TaskCardDragHandlers;
  onOpen: () => void;
  onStatusChange: (status: NoteStatus | null) => void;
}

export function TaskCard({
  task, today, hiddenCategoryNames, busy, singleColumn, dragHandlers, onOpen, onStatusChange,
}: TaskCardProps) {
  const [phoneSheet, setPhoneSheet] = useState<PhoneSheet>(null);
  const closePhoneSheet = () => setPhoneSheet(null);
  const title = taskDisplayTitle(task);
  const classNames = ['task-card'];
  if (task.status === 'cancelled') classNames.push('task-card--cancelled');
  if (isPlainNoteEntry(task)) classNames.push('task-card--plain-note');
  if (task.priority !== 'standard') classNames.push(`task-card--priority-${task.priority}`);
  const statusKey = taskStatusKey(task.status);
  const statusLabel = TASK_STATUS_LABELS[statusKey];
  return (
    <li className={classNames.join(' ')} data-task-id={task.id} aria-busy={busy}>
      {!singleColumn && (
        <span
          className="task-card__drag-handle"
          draggable
          title="Drag to another column"
          aria-hidden="true"
          {...dragHandlers}
        >
          <Icon name="drag_indicator" size={DRAG_HANDLE_ICON_SIZE} />
        </span>
      )}
      <button type="button" className="task-card__open" onClick={onOpen}>
        <span className="task-card__title">{title}</span>
        <TaskMetaLine task={task} today={today} hiddenCategoryNames={hiddenCategoryNames} showProgress={!singleColumn} />
      </button>
      {singleColumn ? (
        <div className="task-card__phone-actions">
          <button
            type="button"
            className={`btn btn--ghost btn--sm task-status-trigger task-status-trigger--${statusKey}`}
            aria-label={`Move ${title}, now ${statusLabel}`}
            title="Move to another status"
            aria-haspopup="dialog"
            disabled={busy}
            onClick={() => setPhoneSheet('move')}
          >
            <Icon name={TASK_STATUS_ICONS[statusKey]} size={PHONE_ACTION_ICON_SIZE} />
            <span className="task-status-trigger__label">{statusLabel}</span>
            <Icon name="unfold_more" size={PHONE_ACTION_ICON_SIZE} />
          </button>
          {task.progress && (
            <button
              type="button"
              className="btn btn--ghost btn--sm task-card__checklist-button"
              aria-label={`Checklist of ${title}: ${task.progress.done} of ${task.progress.total} done`}
              aria-haspopup="dialog"
              onClick={() => setPhoneSheet('checklist')}
            >
              <Icon name="checklist" size={PHONE_ACTION_ICON_SIZE} />
              {taskProgressLabel(task)}
            </button>
          )}
        </div>
      ) : (
        <TaskStatusMenu task={task} busy={busy} onStatusChange={onStatusChange} />
      )}
      {phoneSheet === 'move' && (
        <TaskMoveSheet task={task} busy={busy} onClose={closePhoneSheet} onStatusChange={onStatusChange} />
      )}
      {phoneSheet === 'checklist' && (
        <TaskChecklistSheet task={task} onClose={closePhoneSheet} onOpenTask={onOpen} />
      )}
    </li>
  );
}
