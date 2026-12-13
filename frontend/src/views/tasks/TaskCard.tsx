// One board card: drag handle, the title button that opens the note, the status control and one
// meta line. The handle and the status control are siblings of the open button (not inside it),
// so keyboard and touch users can reach each on its own and a status change never opens the note.

import { Icon } from '../../components/Icon';
import type { NoteStatus, TaskEntry } from '../../types';
import { TaskMetaLine } from './TaskMetaLine';
import { TaskStatusMenu } from './TaskStatusMenu';
import { isPlainNoteEntry, taskDisplayTitle } from './taskModel';
import type { TaskCardDragHandlers } from './useTaskBoardDrag';

const DRAG_HANDLE_ICON_SIZE = 18;

interface TaskCardProps {
  task: TaskEntry;
  today: string;
  hiddenCategoryNames: ReadonlySet<string>;
  busy: boolean;
  dragHandlers: TaskCardDragHandlers;
  onOpen: () => void;
  onStatusChange: (status: NoteStatus | null) => void;
}

export function TaskCard({ task, today, hiddenCategoryNames, busy, dragHandlers, onOpen, onStatusChange }: TaskCardProps) {
  const title = taskDisplayTitle(task);
  const classNames = ['task-card'];
  if (task.status === 'cancelled') classNames.push('task-card--cancelled');
  if (isPlainNoteEntry(task)) classNames.push('task-card--plain-note');
  if (task.priority !== 'standard') classNames.push(`task-card--priority-${task.priority}`);
  return (
    <li className={classNames.join(' ')} data-task-id={task.id} aria-busy={busy}>
      <span
        className="task-card__drag-handle"
        draggable
        title="Drag to another column"
        aria-hidden="true"
        {...dragHandlers}
      >
        <Icon name="drag_indicator" size={DRAG_HANDLE_ICON_SIZE} />
      </span>
      <button type="button" className="task-card__open" onClick={onOpen}>
        <span className="task-card__title">{title}</span>
        <TaskMetaLine task={task} today={today} hiddenCategoryNames={hiddenCategoryNames} />
      </button>
      <TaskStatusMenu task={task} busy={busy} onStatusChange={onStatusChange} />
    </li>
  );
}
