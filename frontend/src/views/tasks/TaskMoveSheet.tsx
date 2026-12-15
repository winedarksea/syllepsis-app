// Phone board: "Move" on a card opens this sheet of every status, the current one marked. Choosing
// one hands it to the board's usual status path, so Done on a task with unchecked items still
// opens FinishTaskDialog; "Finish with follow-up…" opens it on any task. Replaces drag, which cannot reach the other columns behind phone tabs.

import { Dialog } from '../../components/Dialog';
import { Icon } from '../../components/Icon';
import type { NoteStatus, TaskEntry } from '../../types';
import { followUpChoiceLabel } from './taskHandoff';
import { isPlainNoteEntry, TASK_STATUS_CHOICES, TASK_STATUS_ICONS, TASK_STATUS_LABELS, taskDisplayTitle, taskStatusKey } from './taskModel';
import './TaskSheets.css';

const STATUS_ICON_SIZE = 18;
const FOLLOW_UP_ICON = 'playlist_add';

interface TaskMoveSheetProps {
  task: TaskEntry;
  busy: boolean;
  onClose: () => void;
  onStatusChange: (status: NoteStatus | null) => void;
  onFinishWithFollowUp: () => void;
}

/** Mount only while open (the card holds the open state). */
export function TaskMoveSheet({ task, busy, onClose, onStatusChange, onFinishWithFollowUp }: TaskMoveSheetProps) {
  const currentKey = taskStatusKey(task.status);
  const followUpLabel = isPlainNoteEntry(task) ? null : followUpChoiceLabel(task.status, task.handoff);
  const chooseStatus = (status: NoteStatus | null) => {
    onClose();
    if (taskStatusKey(status) !== currentKey) onStatusChange(status);
  };
  return (
    <Dialog
      open
      onClose={onClose}
      sheet
      size="sm"
      className="task-move-sheet"
      title={`Move “${taskDisplayTitle(task)}”`}
      actions={<button type="button" className="btn" onClick={onClose}>Cancel</button>}
    >
      <ul className="task-move-sheet__choices" aria-label="Statuses">
        {TASK_STATUS_CHOICES.map((status) => {
          const key = taskStatusKey(status);
          const isCurrent = key === currentKey;
          return (
            <li key={key}>
              <button
                type="button"
                className={isCurrent ? 'task-move-sheet__choice is-current' : 'task-move-sheet__choice'}
                aria-current={isCurrent ? 'true' : undefined}
                disabled={busy}
                onClick={() => chooseStatus(status)}
              >
                <Icon name={TASK_STATUS_ICONS[key]} size={STATUS_ICON_SIZE} />
                <span className="task-move-sheet__choice-label">{TASK_STATUS_LABELS[key]}</span>
                {isCurrent && <span className="task-move-sheet__current">Current</span>}
              </button>
            </li>
          );
        })}
        {followUpLabel && (
          <li className="task-move-sheet__separator">
            <button
              type="button"
              className="task-move-sheet__choice"
              disabled={busy}
              onClick={() => { onClose(); onFinishWithFollowUp(); }}
            >
              <Icon name={FOLLOW_UP_ICON} size={STATUS_ICON_SIZE} />
              <span className="task-move-sheet__choice-label">{followUpLabel}</span>
            </button>
          </li>
        )}
      </ul>
    </Dialog>
  );
}
