// Loads the Tasks view's entries and applies status changes. The last list is kept per book and
// scope in memory, so returning from a note shows it at once (and the remembered scroll position
// has something to land on) while a fresh read replaces it.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { localDateString } from '../../lib/localDate';
import { useStore } from '../../lib/store';
import { showErrorToast } from '../../lib/toastStore';
import type { NoteDto, NoteStatus, TaskEntry, TaskListScope } from '../../types';
import { isFinishedTask } from './taskModel';

interface CachedTaskList {
  bookPath: string;
  scope: TaskListScope;
  tasks: TaskEntry[];
}

let lastShownTaskList: CachedTaskList | null = null;

/** Tests only: forget the list kept between mounts. */
export function forgetCachedTaskListForTests() {
  lastShownTaskList = null;
}

function cachedTasksFor(bookPath: string | null, scope: TaskListScope): TaskEntry[] | null {
  if (!lastShownTaskList || lastShownTaskList.bookPath !== bookPath || lastShownTaskList.scope !== scope) return null;
  return lastShownTaskList.tasks;
}

function shownListKey(bookPath: string | null, scope: TaskListScope): string {
  return JSON.stringify([bookPath, scope]);
}

/** `task` after a status change saved as `note`: the fields the command can move. `aged_out` is
 * left false until the refetch, since a task finished just now is not old. */
function taskAfterStatusChange(task: TaskEntry, note: NoteDto): TaskEntry {
  const dates = note.metadata.dates;
  const status = note.metadata.status ?? null;
  return {
    ...task,
    status,
    started: dates.started?.date ?? null,
    completed: dates.completed?.date ?? null,
    updated: dates.updated,
    aged_out: task.aged_out && isFinishedTask({ status }),
  };
}

export interface TaskListState {
  /** Null until the first read lands (or when no cached copy exists). */
  tasks: TaskEntry[] | null;
  loadError: unknown;
  /** The task whose status change is in flight. */
  busyTaskId: string | null;
  changeTaskStatus: (taskId: string, status: NoteStatus | null) => Promise<void>;
  reload: () => void;
}

export function useTaskList(scope: TaskListScope): TaskListState {
  const bookPath = useStore((state) => state.book?.path ?? null);
  const [tasks, setTasks] = useState<TaskEntry[] | null>(() => cachedTasksFor(bookPath, scope));
  const [loadError, setLoadError] = useState<unknown>(null);
  const [busyTaskId, setBusyTaskId] = useState<string | null>(null);
  const requestSequence = useRef(0);
  // Which book and scope the view shows now. A status change compares it after its round trip,
  // since its closure still holds the book and scope it started under.
  const shownListKeyRef = useRef(shownListKey(bookPath, scope));

  const showTasks = useCallback((nextTasks: TaskEntry[]) => {
    setTasks(nextTasks);
    if (bookPath !== null) lastShownTaskList = { bookPath, scope, tasks: nextTasks };
  }, [bookPath, scope]);

  const reload = useCallback(() => {
    const sequence = ++requestSequence.current;
    api.taskList(localDateString(), scope)
      .then((nextTasks) => {
        if (requestSequence.current !== sequence) return;
        showTasks(nextTasks);
        setLoadError(null);
      })
      .catch((error) => {
        if (requestSequence.current === sequence) setLoadError(error);
      });
  }, [scope, showTasks]);

  useEffect(() => {
    shownListKeyRef.current = shownListKey(bookPath, scope);
    // A scope switch must not show the other scope's list under the new filter.
    setTasks(cachedTasksFor(bookPath, scope));
    reload();
    return () => { requestSequence.current += 1; };
  }, [bookPath, scope, reload]);

  const changeTaskStatus = useCallback(async (taskId: string, status: NoteStatus | null) => {
    const listKeyAtStart = shownListKey(bookPath, scope);
    setBusyTaskId(taskId);
    try {
      const saved = await api.setNoteWorkflowStatus(taskId, status, localDateString());
      // The scope or book changed meanwhile: the list on screen is another one, already being
      // read fresh by the effect, so patching or rereading under the old scope would replace it.
      if (shownListKeyRef.current !== listKeyAtStart) return;
      setTasks((current) => {
        if (!current) return current;
        return current.map((task) => (task.id === taskId ? taskAfterStatusChange(task, saved) : task));
      });
      if (bookPath !== null && lastShownTaskList?.bookPath === bookPath && lastShownTaskList.scope === scope) {
        lastShownTaskList = {
          ...lastShownTaskList,
          tasks: lastShownTaskList.tasks.map((task) => (task.id === taskId ? taskAfterStatusChange(task, saved) : task)),
        };
      }
      // Progress and aging come from the backend's rules; read them back rather than guess.
      reload();
    } catch (error) {
      showErrorToast(error, 'Could not change the status');
    } finally {
      setBusyTaskId(null);
    }
  }, [bookPath, scope, reload]);

  return { tasks, loadError, busyTaskId, changeTaskStatus, reload };
}
