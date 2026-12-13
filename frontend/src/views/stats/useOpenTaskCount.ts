// Statistics' "Open tasks" figure: the Tasks view's own list (task_list, Tasks scope) minus done and
// cancelled, so the number matches what the Tasks board shows rather than a second definition.

import { useCallback, useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { localDateString } from '../../lib/localDate';
import { isFinishedTask } from '../tasks/taskModel';
import type { OpenTaskCountState } from './statTiles';

export function useOpenTaskCount(): { openTasks: OpenTaskCountState; reloadOpenTasks: () => void } {
  const [openTasks, setOpenTasks] = useState<OpenTaskCountState>({ status: 'loading' });
  // A Refresh while a read is in flight must not let the older answer land last.
  const requestSequence = useRef(0);

  const readOpenTaskCount = useCallback(async () => {
    const sequence = ++requestSequence.current;
    setOpenTasks({ status: 'loading' });
    try {
      const tasks = await api.taskList(localDateString(), 'tasks');
      if (requestSequence.current !== sequence) return;
      setOpenTasks({ status: 'loaded', count: tasks.filter((task) => !isFinishedTask(task)).length });
    } catch {
      // The tile says the list could not be read; the rest of Statistics is unaffected.
      if (requestSequence.current === sequence) setOpenTasks({ status: 'failed' });
    }
  }, []);

  useEffect(() => {
    void readOpenTaskCount();
    return () => { requestSequence.current += 1; };
  }, [readOpenTaskCount]);

  const reloadOpenTasks = useCallback(() => { void readOpenTaskCount(); }, [readOpenTaskCount]);
  return { openTasks, reloadOpenTasks };
}
