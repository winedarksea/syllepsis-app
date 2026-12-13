// The one meta line under a task's title: due date, checklist progress ("2/3"), a non-default
// importance, and its visible categories. Default values (standard importance, the to-do kind)
// are left out so the line only says what sets this task apart.

import { Icon } from '../../components/Icon';
import { formatDateTime } from '../../lib/formatDate';
import type { TaskEntry } from '../../types';
import { taskIsOverdue, taskPriorityLabel, taskProgressLabel, visibleTaskCategories } from './taskModel';

const STAR_ICON_SIZE = 14;

interface TaskMetaLineProps {
  task: TaskEntry;
  /** The user's local day, `YYYY-MM-DD`, for "overdue". */
  today: string;
  hiddenCategoryNames: ReadonlySet<string>;
  /** False where the card shows the checklist count as its own button (phone board). */
  showProgress?: boolean;
}

export function TaskMetaLine({ task, today, hiddenCategoryNames, showProgress = true }: TaskMetaLineProps) {
  const progress = showProgress ? taskProgressLabel(task) : null;
  const priority = taskPriorityLabel(task.priority);
  const categories = visibleTaskCategories(task, hiddenCategoryNames);
  const overdue = taskIsOverdue(task, today);
  if (!task.due && !progress && !priority && categories.length === 0 && !task.starred) return null;
  return (
    <span className="list-row__meta-line task-meta-line">
      {task.starred && (
        <span className="task-meta-line__star" aria-label="Starred">
          <Icon name="star" size={STAR_ICON_SIZE} fill />
        </span>
      )}
      {task.due && (
        <span className={overdue ? 'task-meta-line__due is-overdue' : 'task-meta-line__due'}>
          {overdue ? 'Overdue ' : 'Due '}
          <time dateTime={task.due}>{formatDateTime(task.due, 'monthDay')}</time>
        </span>
      )}
      {progress && <span aria-label={`${progress} checklist items done`}>{progress}</span>}
      {priority && <span>{priority}</span>}
      {categories.length > 0 && <span>{categories.map((category) => `#${category}`).join(' ')}</span>}
    </span>
  );
}
