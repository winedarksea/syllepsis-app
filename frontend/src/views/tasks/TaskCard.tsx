// One board card: drag handle, the title button that opens the note, the status control and one
// meta line. The handle and the status control are siblings of the open button (not inside it),
// so keyboard and touch users can reach each on its own and a status change never opens the note.
// Single-column (phone) board: no handle, since the other columns sit behind tabs that are not drop
// targets. Move (a status sheet) takes the status control's place. The checklist count and the
// handoff lines' links are siblings as well, on every width.

import { useState } from 'react';
import { Icon } from '../../components/Icon';
import type { NoteStatus, TaskEntry } from '../../types';
import { TaskChecklistButton } from './TaskChecklistButton';
import { TaskHandoffLines } from './TaskHandoffLines';
import { TaskMetaLine } from './TaskMetaLine';
import { TaskNextItemLine } from './TaskNextItemLine';
import { TaskMoveSheet } from './TaskMoveSheet';
import { TaskStatusMenu } from './TaskStatusMenu';
import {
  isPlainNoteEntry, TASK_STATUS_ICONS, TASK_STATUS_LABELS, taskDisplayTitle, taskStatusKey,
} from './taskModel';
import type { TaskCardDragHandlers } from './useTaskBoardDrag';

const DRAG_HANDLE_ICON_SIZE = 18;
const PHONE_ACTION_ICON_SIZE = 16;

interface TaskCardProps {
  task: TaskEntry;
  today: string;
  hiddenCategoryNames: ReadonlySet<string>;
  busy: boolean;
  /** Phone board: Move instead of the drag handle and status menu. */
  singleColumn: boolean;
  dragHandlers: TaskCardDragHandlers;
  onOpen: () => void;
  onStatusChange: (status: NoteStatus | null) => void;
  onFinishWithFollowUp: () => void;
  onOpenChecklist: () => void;
  /** Opens the other side of this task's handoff. */
  onOpenLinkedNote: (noteId: string) => void;
}

export function TaskCard({
  task, today, hiddenCategoryNames, busy, singleColumn, dragHandlers, onOpen, onStatusChange,
  onFinishWithFollowUp, onOpenChecklist, onOpenLinkedNote,
}: TaskCardProps) {
  const [moveSheetOpen, setMoveSheetOpen] = useState(false);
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
        <TaskNextItemLine task={task} />
        <TaskMetaLine task={task} today={today} hiddenCategoryNames={hiddenCategoryNames} />
      </button>
      <div className="task-card__actions">
        {singleColumn ? (
          <button
            type="button"
            className={`btn btn--ghost btn--sm task-status-trigger task-status-trigger--${statusKey}`}
            aria-label={`Move ${title}, now ${statusLabel}`}
            title="Move to another status"
            aria-haspopup="dialog"
            disabled={busy}
            onClick={() => setMoveSheetOpen(true)}
          >
            <Icon name={TASK_STATUS_ICONS[statusKey]} size={PHONE_ACTION_ICON_SIZE} />
            <span className="task-status-trigger__label">{statusLabel}</span>
            <Icon name="unfold_more" size={PHONE_ACTION_ICON_SIZE} />
          </button>
        ) : (
          <TaskStatusMenu
            task={task}
            busy={busy}
            onStatusChange={onStatusChange}
            onFinishWithFollowUp={onFinishWithFollowUp}
          />
        )}
        <TaskChecklistButton task={task} onOpenChecklist={onOpenChecklist} />
      </div>
      <TaskHandoffLines
        taskTitle={title}
        status={task.status}
        handoff={task.handoff}
        continues={task.continues}
        onOpenNote={onOpenLinkedNote}
      />
      {moveSheetOpen && (
        <TaskMoveSheet
          task={task}
          busy={busy}
          onClose={() => setMoveSheetOpen(false)}
          onStatusChange={onStatusChange}
          onFinishWithFollowUp={onFinishWithFollowUp}
        />
      )}
    </li>
  );
}
