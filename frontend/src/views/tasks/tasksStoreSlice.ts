// The Tasks view's part of the app store: per-book preferences (persisted) and where the view was
// left (column, scroll, last opened card; session only). Both reset when a book opens, through
// `tasksStateForNewlyOpenedBook`, so one book's place never leaks into another.
//
// Scroll offsets are written when scrolling pauses (TASKS_SCROLL_SAVE_DELAY_MS) and when a pane
// detaches, never per scroll event: many components read the whole store, and a write per scroll
// frame would re-render all of them.

import type { BookInfo } from '../../types';
import type { TaskBoardColumnId } from './taskModel';
import { readTaskPreferences, writeTaskPreferences, type TaskPreferences } from './taskPreferences';

export interface TasksViewPosition {
  /** The column a phone shows (desktop shows all three). */
  boardColumn: TaskBoardColumnId;
  /** Scroll offset per scrolling pane (`list`, or `board:<column>`). */
  scrollTopByPane: Record<string, number>;
  /** The card or row last opened, refocused on return so keyboard and screen reader users land
   * where they left. */
  focusedTaskId: string | null;
  /** The Completion log is shown instead of the board or list. Session only: the saved layout
   * preference stays Board or List. */
  completionLogShown: boolean;
}

export const INITIAL_TASKS_VIEW_POSITION: TasksViewPosition = {
  boardColumn: 'todo',
  scrollTopByPane: {},
  focusedTaskId: null,
  completionLogShown: false,
};

export interface TasksStoreSlice {
  taskPreferences: TaskPreferences;
  setTaskPreferences: (changes: Partial<TaskPreferences>) => void;
  tasksViewPosition: TasksViewPosition;
  setTasksViewPosition: (changes: Partial<TasksViewPosition>) => void;
}

interface TasksSliceHost extends TasksStoreSlice {
  book: BookInfo | null;
}

type TasksSliceSetter = (update: (state: TasksSliceHost) => Partial<TasksSliceHost>) => void;

export function tasksStateForNewlyOpenedBook(book: BookInfo | null) {
  return {
    taskPreferences: readTaskPreferences(book),
    tasksViewPosition: INITIAL_TASKS_VIEW_POSITION,
  };
}

export function createTasksStoreSlice(set: TasksSliceSetter): TasksStoreSlice {
  return {
    ...tasksStateForNewlyOpenedBook(null),
    setTaskPreferences: (changes) =>
      set((state) => ({ taskPreferences: writeTaskPreferences(state.book, state.taskPreferences, changes) })),
    setTasksViewPosition: (changes) =>
      set((state) => ({ tasksViewPosition: { ...state.tasksViewPosition, ...changes } })),
  };
}
