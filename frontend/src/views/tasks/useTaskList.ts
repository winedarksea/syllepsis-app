// Loads the Tasks view's entries and applies status changes (a reopening offers Undo). The last
// list is kept per book and scope in memory, so returning from a note shows it at once (and the
// remembered scroll position has something to land on) while a fresh read replaces it.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { localDateString } from '../../lib/localDate';
import { useStore } from '../../lib/store';
import { showErrorToast } from '../../lib/toastStore';
import type { NoteChecklist, NoteDto, NoteStatus, TaskEntry, TaskListScope } from '../../types';
import { isFinishedTask, taskDisplayTitle } from './taskModel';
import { offerUndoIfReopened } from './taskReopeningUndo';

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
    // A reopening marks the latest handoff, which must stop showing its counts at once.
    handoff: note.metadata.handoff?.handed_off_to?.at(-1) ?? null,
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
  /** Shows a checklist just read or ticked; the rest of the entry waits for `reload`. */
  showChecklistProgress: (checklist: NoteChecklist) => void;
  reload: () => void;
}

export function useTaskList(scope: TaskListScope): TaskListState {
  const bookPath = useStore((state) => state.book?.path ?? null);
  const [tasks, setTasks] = useState<TaskEntry[] | null>(() => cachedTasksFor(bookPath, scope));
  // The entries as shown, for a status change to know what it is changing from.
  const shownTasksRef = useRef(tasks);
  useEffect(() => { shownTasksRef.current = tasks; }, [tasks]);
  const [loadError, setLoadError] = useState<unknown>(null);
  const [busyTaskId, setBusyTaskId] = useState<string | null>(null);
  const requestSequence = useRef(0);
  const mountedRef = useRef(false);
  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);
  // Which book and scope the view shows now. A status change compares it after its round trip,
  // since its closure still holds the book and scope it started under.
  const shownListKeyRef = useRef(shownListKey(bookPath, scope));

  const showTasks = useCallback((nextTasks: TaskEntry[]) => {
    setTasks(nextTasks);
    if (bookPath !== null) lastShownTaskList = { bookPath, scope, tasks: nextTasks };
  }, [bookPath, scope]);

  /** Replaces one task on screen and in the kept copy, if that is still this book and scope. */
  const patchTask = useCallback((taskId: string, patch: (task: TaskEntry) => TaskEntry) => {
    const patched = (list: TaskEntry[]) => list.map((task) => (task.id === taskId ? patch(task) : task));
    setTasks((current) => current && patched(current));
    if (bookPath !== null && lastShownTaskList?.bookPath === bookPath && lastShownTaskList.scope === scope) {
      lastShownTaskList = { ...lastShownTaskList, tasks: patched(lastShownTaskList.tasks) };
    }
  }, [bookPath, scope]);

  const showChecklistProgress = useCallback((checklist: NoteChecklist) => {
    const { progress } = checklist;
    patchTask(checklist.note_id, (task) => ({ ...task, progress: progress.total > 0 ? progress : null }));
  }, [patchTask]);

  const reload = useCallback(() => {
    // A checklist's last tick can settle after the view closed; the next mount reads fresh.
    if (!mountedRef.current) return;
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
    const before = shownTasksRef.current?.find((task) => task.id === taskId);
    // The scope or book changed meanwhile: the list on screen is another one, already being read
    // fresh by the effect, so patching or rereading under the old scope would replace it.
    const showSaved = (saved: NoteDto) => {
      if (shownListKeyRef.current !== listKeyAtStart) return;
      patchTask(taskId, (task) => taskAfterStatusChange(task, saved));
      // Progress and aging come from the backend's rules; read them back rather than guess.
      reload();
    };
    setBusyTaskId(taskId);
    try {
      const saved = await api.setNoteWorkflowStatus(taskId, status, localDateString());
      showSaved(saved);
      if (before) {
        offerUndoIfReopened({
          noteId: taskId, title: taskDisplayTitle(before), status: before.status ?? null,
          completed: before.completed ?? null, started: before.started ?? null,
        }, saved, showSaved);
      }
    } catch (error) {
      showErrorToast(error, 'Could not change the status');
    } finally {
      setBusyTaskId(null);
    }
  }, [bookPath, scope, patchTask, reload]);

  return { tasks, loadError, busyTaskId, changeTaskStatus, showChecklistProgress, reload };
}
