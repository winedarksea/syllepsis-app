// A task's checklist count ("1/3") as the button that opens its checklist. A sibling of the row's
// open button, so it can be reached on its own. Nothing renders for a task without a checklist,
// which includes a PIN-locked one (the backend sends no count for it).

import { Icon } from '../../components/Icon';
import type { TaskEntry } from '../../types';
import { taskDisplayTitle, taskProgressLabel } from './taskModel';

const CHECKLIST_ICON_SIZE = 16;

export function TaskChecklistButton({ task, onOpenChecklist }: { task: TaskEntry; onOpenChecklist: () => void }) {
  if (!task.progress) return null;
  return (
    <button
      type="button"
      className="btn btn--ghost btn--sm task-checklist-button"
      // Holds the visible "1/3", so voice control can press it by what is on screen.
      aria-label={`Checklist of ${taskDisplayTitle(task)}: ${taskProgressLabel(task)} done`}
      title="Open the checklist"
      aria-haspopup="dialog"
      onClick={onOpenChecklist}
    >
      <Icon name="checklist" size={CHECKLIST_ICON_SIZE} />
      {taskProgressLabel(task)}
    </button>
  );
}
