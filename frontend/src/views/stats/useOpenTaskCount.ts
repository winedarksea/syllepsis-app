// Statistics' "Open tasks" figure: the Tasks view's own list (task_list, Tasks scope) minus done and
// cancelled, so the number matches what the Tasks board shows rather than a second definition. The
// overdue detail uses the same list, so hidden or locked to-dos never show up in either number.
//
// task_list reads every note, so it only runs while the Progress row is on screen (`active`). A
// Refresh on another tab marks the count stale and it is re-read when Overview is shown again.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { localDateString } from '../../lib/localDate';
import { isFinishedTask, taskIsOverdue } from '../tasks/taskModel';
import type { OpenTaskCountState } from './statTiles';

export function useOpenTaskCount(active: boolean): { openTasks: OpenTaskCountState; reloadOpenTasks: () => void } {
  const [openTasks, setOpenTasks] = useState<OpenTaskCountState>({ status: 'loading' });
  // Whether the current count still needs reading (first show, or a Refresh while off screen).
  const [countIsStale, setCountIsStale] = useState(true);
  // A Refresh while a read is in flight must not let the older answer land last.
  const requestSequence = useRef(0);

  const readOpenTaskCount = useCallback(async () => {
    const sequence = ++requestSequence.current;
    setOpenTasks({ status: 'loading' });
    try {
      const today = localDateString();
      const tasks = await api.taskList(today, 'tasks');
      if (requestSequence.current !== sequence) return;
      setOpenTasks({
        status: 'loaded',
        count: tasks.filter((task) => !isFinishedTask(task)).length,
        overdueCount: tasks.filter((task) => taskIsOverdue(task, today)).length,
      });
    } catch {
      // The tile says the list could not be read; the rest of Statistics is unaffected.
      if (requestSequence.current === sequence) setOpenTasks({ status: 'failed' });
    }
  }, []);

  useEffect(() => {
    if (!active || !countIsStale) return;
    setCountIsStale(false);
    void readOpenTaskCount();
  }, [active, countIsStale, readOpenTaskCount]);

  // Unmount: drop any answer still in flight.
  useEffect(() => () => { requestSequence.current += 1; }, []);

  const reloadOpenTasks = useCallback(() => { setCountIsStale(true); }, []);
  return { openTasks, reloadOpenTasks };
}
