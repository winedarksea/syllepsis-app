// The list layout: one group per status in workflow order, each row a `.list-row` whose body opens
// the note and whose status control sits beside it. Archived stays folded until asked for.

import { useState } from 'react';
import { Icon } from '../../components/Icon';
import type { NoteStatus, TaskEntry } from '../../types';
import { TaskMetaLine } from './TaskMetaLine';
import { TaskStatusMenu } from './TaskStatusMenu';
import { taskDisplayTitle, type TaskListGroup, type TaskListGroupId } from './taskModel';

const TASK_LIST_PANE_ID = 'list';
const GROUP_TOGGLE_ICON_SIZE = 16;

interface TaskListProps {
  groups: TaskListGroup[];
  today: string;
  hiddenCategoryNames: ReadonlySet<string>;
  busyTaskId: string | null;
  onOpenTask: (taskId: string) => void;
  onStatusChange: (taskId: string, status: NoteStatus | null) => void;
  onNewTask: () => void;
  attachPane: (paneId: string) => (element: HTMLElement | null) => void;
}

export function TaskList({
  groups, today, hiddenCategoryNames, busyTaskId, onOpenTask, onStatusChange, onNewTask, attachPane,
}: TaskListProps) {
  const [openedFoldedGroups, setOpenedFoldedGroups] = useState<ReadonlySet<TaskListGroupId>>(new Set());
  const toggleGroup = (groupId: TaskListGroupId) => setOpenedFoldedGroups((current) => {
    const next = new Set(current);
    if (next.has(groupId)) next.delete(groupId);
    else next.add(groupId);
    return next;
  });

  const renderRow = (task: TaskEntry) => (
    <li key={task.id} className="list-row task-row" data-task-id={task.id} aria-busy={busyTaskId === task.id}>
      <button type="button" className="list-row__body task-row__open" onClick={() => onOpenTask(task.id)}>
        <span className="list-row__title">{taskDisplayTitle(task)}</span>
        <TaskMetaLine task={task} today={today} hiddenCategoryNames={hiddenCategoryNames} />
      </button>
      <TaskStatusMenu
        task={task}
        busy={busyTaskId === task.id}
        onStatusChange={(status) => onStatusChange(task.id, status)}
      />
    </li>
  );

  return (
    <div className="task-list" ref={attachPane(TASK_LIST_PANE_ID)}>
      <div className="list-row-column">
        <div className="task-list__toolbar">
          <button type="button" className="btn btn--ghost btn--sm" onClick={onNewTask}>
            <Icon name="add" size={GROUP_TOGGLE_ICON_SIZE} />
            New task
          </button>
        </div>
        {groups.map((group) => {
          const folded = group.foldedByDefault && !openedFoldedGroups.has(group.id);
          return (
            <section key={group.id} className="task-list__group" aria-label={group.label}>
              {group.foldedByDefault ? (
                <button
                  type="button"
                  className="btn btn--ghost btn--sm task-list__group-toggle"
                  aria-expanded={!folded}
                  onClick={() => toggleGroup(group.id)}
                >
                  <Icon name={folded ? 'expand_more' : 'expand_less'} size={GROUP_TOGGLE_ICON_SIZE} />
                  {group.label} ({group.tasks.length})
                </button>
              ) : (
                <h3 className="task-list__group-heading">
                  {group.label} <span className="task-list__count">{group.tasks.length}</span>
                </h3>
              )}
              {!folded && <ul className="task-list__rows">{group.tasks.map(renderRow)}</ul>}
            </section>
          );
        })}
      </div>
    </div>
  );
}
