// "Next · …" under a task's title: what to do first, beside the count that opens the checklist.

import { nextChecklistItemLine } from '../../lib/nextChecklistItem';
import type { TaskEntry } from '../../types';
import { isFinishedTask, taskDisplayTitle } from './taskModel';

export function TaskNextItemLine({ task }: { task: TaskEntry }) {
  const line = isFinishedTask(task) ? null : nextChecklistItemLine(task.next_open_item, taskDisplayTitle(task));
  return line && <span className="task-next-item">{line}</span>;
}
