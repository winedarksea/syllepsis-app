// Pure rules of the Tasks view: which column or list group a task sits in, how each is ordered,
// the filters, and the one meta line a card or row shows. No React, so every rule is unit-tested.

import type { NoteStatus, Priority, TaskEntry } from '../../types';

export type TaskBoardColumnId = 'todo' | 'active' | 'done';
/** The status a card takes when dropped on a column it is not already in. */
export type TaskBoardDropStatus = 'open' | 'active' | 'done';

export const TASK_BOARD_COLUMNS: { id: TaskBoardColumnId; label: string; dropStatus: TaskBoardDropStatus }[] = [
  { id: 'todo', label: 'To-Do', dropStatus: 'open' },
  { id: 'active', label: 'In progress', dropStatus: 'active' },
  { id: 'done', label: 'Done', dropStatus: 'done' },
];

/** The board shows one column at a time behind tabs at or below this width (TasksView.css uses the
 * same value). There cards get Move and checklist buttons instead of drag, since phone tabs are not
 * drop targets, and the filters open as sheets. */
export const TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX = 760;
export const TASK_BOARD_SINGLE_COLUMN_QUERY = `(max-width: ${TASK_BOARD_SINGLE_COLUMN_MAX_WIDTH_PX}px)`;

/** Material Symbols names for each status, beside its words (never color alone). */
export const TASK_STATUS_ICONS: Record<NoteStatus | 'none', string> = {
  none: 'radio_button_unchecked',
  open: 'radio_button_unchecked',
  active: 'play_circle',
  needs_clarification: 'help',
  deferred: 'schedule',
  cancelled: 'block',
  done: 'task_alt',
};

export const TASK_STATUS_LABELS: Record<NoteStatus | 'none', string> = {
  none: 'No status',
  open: 'Open',
  active: 'In progress',
  needs_clarification: 'Needs clarification',
  deferred: 'Deferred',
  cancelled: 'Cancelled',
  done: 'Done',
};

/** Choices offered by a task's status control, in workflow order; null clears the status. */
export const TASK_STATUS_CHOICES: Array<NoteStatus | null> = [
  null, 'open', 'active', 'needs_clarification', 'deferred', 'done', 'cancelled',
];

export const TASK_PRIORITIES: Priority[] = ['standard', 'important', 'core'];
const DEFAULT_TASK_PRIORITY: Priority = 'standard';

export const TASK_PRIORITY_LABELS: Record<Priority, string> = {
  standard: 'Standard',
  important: 'Important',
  core: 'Core',
};

export function taskStatusKey(status: NoteStatus | null | undefined): NoteStatus | 'none' {
  return status ?? 'none';
}

export function isFinishedTask(task: Pick<TaskEntry, 'status'>): boolean {
  return task.status === 'done' || task.status === 'cancelled';
}

/** A note listed only because the scope is "All notes": not a to-do and no workflow status. */
export function isPlainNoteEntry(task: Pick<TaskEntry, 'kind' | 'status'>): boolean {
  return task.kind !== 'todo' && !task.status;
}

export function taskBoardColumnForStatus(status: NoteStatus | null | undefined): TaskBoardColumnId {
  if (status === 'active') return 'active';
  if (status === 'done' || status === 'cancelled') return 'done';
  return 'todo';
}

/**
 * Status a card takes when dropped on a column, or null when it already sits there. Dropping
 * inside its own column must not rewrite the status: deferred and cancelled share a column with
 * open and done, so a column-level mapping would collapse them.
 */
export function taskDropStatusForColumn(
  currentStatus: NoteStatus | null | undefined,
  column: TaskBoardColumnId,
): TaskBoardDropStatus | null {
  if (taskBoardColumnForStatus(currentStatus) === column) return null;
  return TASK_BOARD_COLUMNS.find((entry) => entry.id === column)?.dropStatus ?? null;
}

export interface TaskFilters {
  /** Empty means every category. */
  selectedCategories: string[];
  selectedPriorities: Priority[];
  /** Categories hidden in lists. Cards and chips leave them out, so the filter must too: a task
   * tagged only with hidden ones looks uncategorized and is kept like one. */
  hiddenCategoryNames: ReadonlySet<string>;
}

/** Filters by category and importance. Uncategorized tasks have no category to match and no
 * toggle of their own, so the category filter never hides them. */
export function filterTasks(tasks: TaskEntry[], filters: TaskFilters): TaskEntry[] {
  const categorySet = new Set(filters.selectedCategories);
  const prioritySet = new Set(filters.selectedPriorities);
  return tasks.filter((task) => {
    if (!prioritySet.has(task.priority)) return false;
    if (categorySet.size === 0) return true;
    const shownCategories = task.categories.filter((category) => !filters.hiddenCategoryNames.has(category));
    if (shownCategories.length === 0) return true;
    return shownCategories.some((category) => categorySet.has(category));
  });
}

/** Categories offered as filter chips: those on the listed tasks, minus hidden ones, sorted. */
export function taskFilterCategories(tasks: TaskEntry[], hiddenCategoryNames: ReadonlySet<string>): string[] {
  const names = new Set(tasks.flatMap((task) => task.categories));
  return Array.from(names)
    .filter((name) => !hiddenCategoryNames.has(name))
    .sort((left, right) => left.localeCompare(right));
}

/** Done-column content: recent Done first, Cancelled apart, then everything aged out folded
 * under "Archived (n)". Aging is display-only; nothing is written to a note. */
export interface DoneColumnGroups {
  done: TaskEntry[];
  cancelled: TaskEntry[];
  archived: TaskEntry[];
}

export interface TaskBoardGroups {
  todo: TaskEntry[];
  active: TaskEntry[];
  done: DoneColumnGroups;
}

export function groupTasksForBoard(tasks: TaskEntry[]): TaskBoardGroups {
  const groups: TaskBoardGroups = { todo: [], active: [], done: { done: [], cancelled: [], archived: [] } };
  for (const task of tasks) {
    const column = taskBoardColumnForStatus(task.status);
    if (column === 'todo') groups.todo.push(task);
    else if (column === 'active') groups.active.push(task);
    else if (task.aged_out) groups.done.archived.push(task);
    else if (task.status === 'cancelled') groups.done.cancelled.push(task);
    else groups.done.done.push(task);
  }
  groups.todo.sort(compareOpenTasks);
  groups.active.sort(compareOpenTasks);
  groups.done.done.sort(compareFinishedTasks);
  groups.done.cancelled.sort(compareFinishedTasks);
  groups.done.archived.sort(compareFinishedTasks);
  return groups;
}

export function boardColumnTaskCount(groups: TaskBoardGroups, column: TaskBoardColumnId): number {
  if (column === 'done') return groups.done.done.length + groups.done.cancelled.length + groups.done.archived.length;
  return groups[column].length;
}

export type TaskListGroupId = 'active' | 'open' | 'needs_clarification' | 'deferred' | 'notes' | 'done' | 'cancelled' | 'archived';

export interface TaskListGroup {
  id: TaskListGroupId;
  label: string;
  tasks: TaskEntry[];
  /** Folded until opened (Archived). */
  foldedByDefault: boolean;
}

const TASK_LIST_GROUP_LABELS: Record<TaskListGroupId, string> = {
  active: 'In progress',
  open: 'To do',
  needs_clarification: 'Needs clarification',
  deferred: 'Deferred',
  notes: 'Other notes',
  done: 'Done',
  cancelled: 'Cancelled',
  archived: 'Archived',
};

const TASK_LIST_GROUP_ORDER: TaskListGroupId[] = [
  'active', 'open', 'needs_clarification', 'deferred', 'notes', 'done', 'cancelled', 'archived',
];

function taskListGroupFor(task: TaskEntry): TaskListGroupId {
  if (task.aged_out) return 'archived';
  if (isPlainNoteEntry(task)) return 'notes';
  switch (task.status) {
    case 'active': return 'active';
    case 'needs_clarification': return 'needs_clarification';
    case 'deferred': return 'deferred';
    case 'done': return 'done';
    case 'cancelled': return 'cancelled';
    default: return 'open';
  }
}

/** The To-Do column's sections, in the column's order, empty ones left out: ready work, then what
 * needs an answer, what was put off, and plain notes. */
export function splitTodoColumn(todo: TaskEntry[]): Pick<TaskListGroup, 'id' | 'label' | 'tasks'>[] {
  return TASK_LIST_GROUP_ORDER
    .map((id) => ({ id, label: TASK_LIST_GROUP_LABELS[id], tasks: todo.filter((task) => taskListGroupFor(task) === id) }))
    .filter((section) => section.tasks.length > 0);
}

/** The list layout: one group per status in workflow order, empty groups left out. */
export function groupTasksForList(tasks: TaskEntry[]): TaskListGroup[] {
  const byGroup = new Map<TaskListGroupId, TaskEntry[]>();
  for (const task of tasks) {
    const groupId = taskListGroupFor(task);
    byGroup.set(groupId, [...(byGroup.get(groupId) ?? []), task]);
  }
  return TASK_LIST_GROUP_ORDER
    .filter((groupId) => (byGroup.get(groupId)?.length ?? 0) > 0)
    .map((groupId) => {
      const groupTasks = byGroup.get(groupId) ?? [];
      const finished = groupId === 'done' || groupId === 'cancelled' || groupId === 'archived';
      groupTasks.sort(finished ? compareFinishedTasks : compareOpenTasks);
      return {
        id: groupId,
        label: TASK_LIST_GROUP_LABELS[groupId],
        tasks: groupTasks,
        foldedByDefault: groupId === 'archived',
      };
    });
}

/** Real tasks before deferred ones, and both before plain notes ("All notes" scope): a quick
 * to-do must never sink below notes that were never meant as work. */
function openTaskRank(task: TaskEntry): number {
  if (isPlainNoteEntry(task)) return 2;
  return task.status === 'deferred' ? 1 : 0;
}

const ASCENDING = 1;
const DESCENDING = -1;

/** Earliest due date first (undated after dated), then most recently updated. */
function compareOpenTasks(left: TaskEntry, right: TaskEntry): number {
  return openTaskRank(left) - openTaskRank(right)
    || compareDatesUndatedLast(left.due, right.due, ASCENDING)
    || compareUpdatedDescending(left, right);
}

/** Most recently completed first; undated completions last. */
function compareFinishedTasks(left: TaskEntry, right: TaskEntry): number {
  return compareDatesUndatedLast(left.completed, right.completed, DESCENDING)
    || compareUpdatedDescending(left, right);
}

/** `YYYY-MM-DD` strings compare as text. Undated sorts last in either direction. */
function compareDatesUndatedLast(
  left: string | null | undefined,
  right: string | null | undefined,
  direction: typeof ASCENDING | typeof DESCENDING,
): number {
  if (left && right) return direction * left.localeCompare(right);
  if (!left && !right) return 0;
  return left ? -1 : 1;
}

function compareUpdatedDescending(left: TaskEntry, right: TaskEntry): number {
  return Date.parse(right.updated) - Date.parse(left.updated) || left.title.localeCompare(right.title);
}

/** Due before today (`YYYY-MM-DD`, the user's local day) and not finished. */
export function taskIsOverdue(task: TaskEntry, today: string): boolean {
  return !!task.due && task.due < today && !isFinishedTask(task);
}

/** "2/3" for a body checklist, or null when it has none. */
export function taskProgressLabel(task: Pick<TaskEntry, 'progress'>): string | null {
  return task.progress ? `${task.progress.done}/${task.progress.total}` : null;
}

/** Importance worth a chip: the default (standard) is not shown. */
export function taskPriorityLabel(priority: Priority): string | null {
  return priority === DEFAULT_TASK_PRIORITY ? null : TASK_PRIORITY_LABELS[priority];
}

/** Category names a card shows: hidden categories are left out, as in the pickers. */
export function visibleTaskCategories(task: TaskEntry, hiddenCategoryNames: ReadonlySet<string>): string[] {
  return task.categories.filter((category) => !hiddenCategoryNames.has(category));
}

export const UNTITLED_TASK_TITLE = 'Untitled task';

/** Core already falls back to the body's first line; blank remains for a PIN-locked or empty note. */
export function taskDisplayTitle(task: Pick<TaskEntry, 'title'>): string {
  return task.title.trim() || UNTITLED_TASK_TITLE;
}
