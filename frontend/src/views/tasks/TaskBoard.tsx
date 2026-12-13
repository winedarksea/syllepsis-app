// The board layout: To-Do, In progress and Done columns side by side on wide screens, one column
// at a time behind tabs on phones, where cards move through a status sheet instead of drag. Done
// keeps cancelled work apart and folds tasks finished longer ago than the archive setting under
// "Archived (n)" (display only).

import { useState } from 'react';
import { Icon } from '../../components/Icon';
import { useMediaQuery } from '../../lib/useMediaQuery';
import type { NoteStatus, TaskEntry } from '../../types';
import { TaskCard } from './TaskCard';
import {
  boardColumnTaskCount, taskDisplayTitle, taskDropStatusForColumn, TASK_BOARD_COLUMNS, TASK_BOARD_SINGLE_COLUMN_QUERY,
  type TaskBoardColumnId, type TaskBoardGroups,
} from './taskModel';
import { useTaskBoardDrag } from './useTaskBoardDrag';

const NEW_TASK_ICON_SIZE = 16;

function boardPaneId(column: TaskBoardColumnId): string {
  return `board:${column}`;
}

interface TaskBoardProps {
  tasks: TaskEntry[];
  groups: TaskBoardGroups;
  today: string;
  hiddenCategoryNames: ReadonlySet<string>;
  busyTaskId: string | null;
  /** The column a phone shows. */
  phoneColumn: TaskBoardColumnId;
  onPhoneColumnChange: (column: TaskBoardColumnId) => void;
  onOpenTask: (taskId: string) => void;
  onStatusChange: (taskId: string, status: NoteStatus | null) => void;
  onNewTask: () => void;
  attachPane: (paneId: string) => (element: HTMLElement | null) => void;
}

export function TaskBoard({
  tasks, groups, today, hiddenCategoryNames, busyTaskId, phoneColumn, onPhoneColumnChange,
  onOpenTask, onStatusChange, onNewTask, attachPane,
}: TaskBoardProps) {
  const [archivedOpen, setArchivedOpen] = useState(false);
  const singleColumn = useMediaQuery(TASK_BOARD_SINGLE_COLUMN_QUERY);
  const { dragOverColumn, pointerDragPreview, handlersForCard, columnDropHandlers } = useTaskBoardDrag(
    (taskId, column) => {
      const task = tasks.find((entry) => entry.id === taskId);
      if (!task) return;
      const dropStatus = taskDropStatusForColumn(task.status, column);
      if (dropStatus) onStatusChange(taskId, dropStatus);
    },
  );

  const renderCards = (columnTasks: TaskEntry[]) => (
    <ul className="task-card-list">
      {columnTasks.map((task) => (
        <TaskCard
          key={task.id}
          task={task}
          today={today}
          hiddenCategoryNames={hiddenCategoryNames}
          busy={busyTaskId === task.id}
          singleColumn={singleColumn}
          dragHandlers={handlersForCard(task.id, taskDisplayTitle(task))}
          onOpen={() => onOpenTask(task.id)}
          onStatusChange={(status) => onStatusChange(task.id, status)}
        />
      ))}
    </ul>
  );

  const renderColumnBody = (column: TaskBoardColumnId) => {
    if (column !== 'done') {
      const columnTasks = groups[column];
      return (
        <>
          {column === 'todo' && (
            <button type="button" className="btn btn--ghost btn--sm task-board__new-task" onClick={onNewTask}>
              <Icon name="add" size={NEW_TASK_ICON_SIZE} />
              New task
            </button>
          )}
          {columnTasks.length > 0 ? renderCards(columnTasks) : <p className="task-board__empty">Nothing here</p>}
        </>
      );
    }
    const { done, cancelled, archived } = groups.done;
    return (
      <>
        {done.length > 0 ? renderCards(done) : <p className="task-board__empty">Nothing done lately</p>}
        {cancelled.length > 0 && (
          <section className="task-board__subgroup" aria-label="Cancelled">
            <h4 className="task-board__subgroup-heading">Cancelled ({cancelled.length})</h4>
            {renderCards(cancelled)}
          </section>
        )}
        {archived.length > 0 && (
          <section className="task-board__subgroup" aria-label="Archived">
            <button
              type="button"
              className="btn btn--ghost btn--sm task-board__archived-toggle"
              aria-expanded={archivedOpen}
              onClick={() => setArchivedOpen((open) => !open)}
            >
              <Icon name={archivedOpen ? 'expand_less' : 'expand_more'} size={NEW_TASK_ICON_SIZE} />
              Archived ({archived.length})
            </button>
            {archivedOpen && renderCards(archived)}
          </section>
        )}
      </>
    );
  };

  return (
    <div className="task-board">
      <div className="segmented task-board__phone-tabs" role="group" aria-label="Board column">
        {TASK_BOARD_COLUMNS.map((column) => (
          <button
            key={column.id}
            type="button"
            className="segmented__item"
            aria-pressed={phoneColumn === column.id}
            onClick={() => onPhoneColumnChange(column.id)}
          >
            {column.label}
            <span className="task-board__count">{boardColumnTaskCount(groups, column.id)}</span>
          </button>
        ))}
      </div>
      <div className="task-board__columns">
        {TASK_BOARD_COLUMNS.map((column) => (
          <section
            key={column.id}
            aria-label={column.label}
            className={[
              'task-board__column',
              dragOverColumn === column.id ? 'is-drag-over' : '',
              phoneColumn === column.id ? 'is-phone-active' : '',
            ].filter(Boolean).join(' ')}
            {...columnDropHandlers(column.id)}
          >
            <header className="task-board__column-head">
              <h3>{column.label}</h3>
              <span className="task-board__count">{boardColumnTaskCount(groups, column.id)}</span>
            </header>
            <div className="task-board__column-scroll" ref={attachPane(boardPaneId(column.id))}>
              {renderColumnBody(column.id)}
            </div>
          </section>
        ))}
      </div>
      {pointerDragPreview?.dragging && (
        <div
          className="task-board__drag-preview"
          style={{ transform: `translate3d(${pointerDragPreview.currentX}px, ${pointerDragPreview.currentY}px, 0)` }}
        >
          {pointerDragPreview.title}
        </div>
      )}
    </div>
  );
}
