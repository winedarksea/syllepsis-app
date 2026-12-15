// React state for one open checklist sheet, over the tick queue (checklistTickQueue.ts).

import { useEffect, useRef, useState } from 'react';
import type { NoteChecklist } from '../../types';
import {
  createChecklistTickQueue, INITIAL_CHECKLIST_TICK_STATE, type ChecklistTickQueue, type ChecklistTickState,
} from './checklistTickQueue';

export interface TaskChecklistCallbacks {
  onChecklistRead: (checklist: NoteChecklist) => void;
  /** After the sheet closed and its last tick settled, when anything was read back. */
  onTicksSettledAfterClose: () => void;
}

export interface TaskChecklist {
  state: ChecklistTickState;
  tick: (itemIndex: number, checked: boolean) => void;
  whenSettled: () => Promise<boolean>;
}

export function useTaskChecklist(noteId: string, taskTitle: string, callbacks: TaskChecklistCallbacks): TaskChecklist {
  const [state, setState] = useState<ChecklistTickState>(INITIAL_CHECKLIST_TICK_STATE);
  const queueRef = useRef<ChecklistTickQueue | null>(null);
  const latestRef = useRef({ taskTitle, callbacks });
  useEffect(() => { latestRef.current = { taskTitle, callbacks }; });

  useEffect(() => {
    let checklistWasTouched = false;
    const queue = createChecklistTickQueue({
      noteId,
      taskTitle: latestRef.current.taskTitle,
      onStateChange: setState,
      onChecklistRead: (checklist) => {
        checklistWasTouched = true;
        latestRef.current.callbacks.onChecklistRead(checklist);
      },
    });
    queueRef.current = queue;
    void queue.load();
    return () => {
      queue.detach();
      void queue.whenSettled().then(() => {
        if (checklistWasTouched) latestRef.current.callbacks.onTicksSettledAfterClose();
      });
    };
  }, [noteId]);

  return {
    state,
    tick: (itemIndex, checked) => queueRef.current?.tick(itemIndex, checked),
    whenSettled: () => queueRef.current?.whenSettled() ?? Promise.resolve(true),
  };
}
