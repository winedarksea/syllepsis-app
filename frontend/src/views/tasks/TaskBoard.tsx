// The board layout: To-Do, In progress and Done columns side by side on wide screens, one column
// at a time on phones (the header's tabs pick it), where cards move through a status sheet instead
// of drag. To-Do labels work that waits on an answer or on a later day; Done keeps cancelled work apart and folds tasks finished longer ago than the archive
// setting under "Archived (n)" (display only).

import { Fragment, useState } from 'react';
import { Icon } from '../../components/Icon';
import type { NoteStatus, TaskEntry } from '../../types';
import { TaskCard } from './TaskCard';
import {
  boardColumnTaskCount, splitTodoColumn, taskDisplayTitle, taskDropStatusForColumn, TASK_BOARD_COLUMNS,
  type TaskBoardColumnId, type TaskBoardGroups,
} from './taskModel';
import { useTaskBoardDrag } from './useTaskBoardDrag';

const ARCHIVED_TOGGLE_ICON_SIZE = 16;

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
  /** One column at a time (TASK_BOARD_SINGLE_COLUMN_QUERY). */
  singleColumn: boolean;
  onOpenTask: (taskId: string) => void;
  onStatusChange: (taskId: string, status: NoteStatus | null) => void;
  onFinishWithFollowUp: (taskId: string) => void;
  onOpenChecklist: (taskId: string) => void;
  /** Opens the other side of `taskId`'s handoff. */
  onOpenLinkedNote: (taskId: string, linkedNoteId: string) => void;
  attachPane: (paneId: string) => (element: HTMLElement | null) => void;
}

export function TaskBoard({
  tasks, groups, today, hiddenCategoryNames, busyTaskId, phoneColumn, singleColumn,
  onOpenTask, onStatusChange, onFinishWithFollowUp, onOpenChecklist, onOpenLinkedNote, attachPane,
}: TaskBoardProps) {
  const [archivedOpen, setArchivedOpen] = useState(false);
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
          onFinishWithFollowUp={() => onFinishWithFollowUp(task.id)}
          onOpenChecklist={() => onOpenChecklist(task.id)}
          onOpenLinkedNote={(linkedNoteId) => onOpenLinkedNote(task.id, linkedNoteId)}
        />
      ))}
    </ul>
  );

  const renderLabeledGroup = (label: string, groupTasks: TaskEntry[]) => (
    <section key={label} className="task-board__subgroup" aria-label={label}>
      <h4 className="task-board__subgroup-heading">{label} ({groupTasks.length})</h4>
      {renderCards(groupTasks)}
    </section>
  );

  const renderColumnBody = (column: TaskBoardColumnId) => {
    if (column !== 'done') {
      if (groups[column].length === 0) return <p className="task-board__empty">Nothing here</p>;
      if (column === 'active') return renderCards(groups.active);
      return splitTodoColumn(groups.todo).map(({ id, label, tasks: sectionTasks }) => (id === 'open'
        ? <Fragment key={id}>{renderCards(sectionTasks)}</Fragment>
        : renderLabeledGroup(label, sectionTasks)));
    }
    const { done, cancelled, archived } = groups.done;
    return (
      <>
        {done.length > 0 ? renderCards(done) : <p className="task-board__empty">Nothing done lately</p>}
        {cancelled.length > 0 && renderLabeledGroup('Cancelled', cancelled)}
        {archived.length > 0 && (
          <section className="task-board__subgroup" aria-label="Archived">
            <button
              type="button"
              className="btn btn--ghost btn--sm task-board__archived-toggle"
              aria-expanded={archivedOpen}
              onClick={() => setArchivedOpen((open) => !open)}
            >
              <Icon name={archivedOpen ? 'expand_less' : 'expand_more'} size={ARCHIVED_TOGGLE_ICON_SIZE} />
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
