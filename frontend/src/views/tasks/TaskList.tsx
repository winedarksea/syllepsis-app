// The list layout: one group per status in workflow order, each row a `.list-row` whose body opens
// the note; its checklist count and status control sit beside it, its handoff lines under it. Archived stays folded until asked for.

import { useState } from 'react';
import { Icon } from '../../components/Icon';
import type { NoteStatus, TaskEntry } from '../../types';
import { TaskChecklistButton } from './TaskChecklistButton';
import { TaskHandoffLines } from './TaskHandoffLines';
import { TaskMetaLine } from './TaskMetaLine';
import { TaskNextItemLine } from './TaskNextItemLine';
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
  onFinishWithFollowUp: (taskId: string) => void;
  onOpenChecklist: (taskId: string) => void;
  /** Opens the other side of `taskId`'s handoff. */
  onOpenLinkedNote: (taskId: string, linkedNoteId: string) => void;
  attachPane: (paneId: string) => (element: HTMLElement | null) => void;
}

export function TaskList({
  groups, today, hiddenCategoryNames, busyTaskId, onOpenTask, onStatusChange,
  onFinishWithFollowUp, onOpenChecklist, onOpenLinkedNote, attachPane,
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
        <TaskNextItemLine task={task} />
        <TaskMetaLine task={task} today={today} hiddenCategoryNames={hiddenCategoryNames} />
      </button>
      <div className="task-row__controls">
        <TaskChecklistButton task={task} onOpenChecklist={() => onOpenChecklist(task.id)} />
        <TaskStatusMenu
          task={task}
          busy={busyTaskId === task.id}
          onStatusChange={(status) => onStatusChange(task.id, status)}
          onFinishWithFollowUp={() => onFinishWithFollowUp(task.id)}
        />
      </div>
      <TaskHandoffLines
        taskTitle={taskDisplayTitle(task)}
        status={task.status}
        handoff={task.handoff}
        continues={task.continues}
        onOpenNote={(linkedNoteId) => onOpenLinkedNote(task.id, linkedNoteId)}
      />
    </li>
  );

  return (
    <div className="task-list" ref={attachPane(TASK_LIST_PANE_ID)}>
      <div className="list-row-column">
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
