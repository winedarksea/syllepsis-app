// A task's checklist, opened from its count in List and Board: every item, ticked in place. A tick
// shows at once and saves in the background, in order (checklistTickQueue.ts). Ticking the last
// item never finishes the task; the sheet then offers to. A PIN-locked task shows no items.

import { Dialog } from '../../components/Dialog';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { withoutHiddenMarkup } from '../../lib/hiddenMarkup';
import type { NoteChecklistItem, TaskEntry } from '../../types';
import { followUpChoiceLabel } from './taskHandoff';
import { isFinishedTask, taskDisplayTitle, TASK_STATUS_LABELS } from './taskModel';
import { useTaskChecklist, type TaskChecklistCallbacks } from './useTaskChecklist';
import './TaskSheets.css';

const BLANK_ITEM_TEXT = '(empty item)';

interface TaskChecklistSheetProps extends TaskChecklistCallbacks {
  task: TaskEntry;
  onClose: () => void;
  onOpenTask: () => void;
  onMarkDone: () => void;
  onFinishWithFollowUp: () => void;
}

/** Mount only while open: the stored checklist is read once per opening. */
export function TaskChecklistSheet({
  task, onClose, onOpenTask, onMarkDone, onFinishWithFollowUp, onChecklistRead, onTicksSettledAfterClose,
}: TaskChecklistSheetProps) {
  const title = taskDisplayTitle(task);
  const { state, tick, whenSettled } = useTaskChecklist(task.id, title, { onChecklistRead, onTicksSettledAfterClose });
  const { checklist, pendingTicks, notice } = state;

  const itemIsChecked = (item: NoteChecklistItem) => {
    const latestTick = pendingTicks.filter((pending) => pending.itemIndex === item.index).at(-1);
    return latestTick ? latestTick.checked : item.status === 'done';
  };

  // The editor must load the note with the ticks in it; if one was not saved, stay and say why.
  const openTask = async () => {
    if (!(await whenSettled())) return;
    onClose();
    onOpenTask();
  };
  const closeThen = (action: () => void) => {
    onClose();
    action();
  };

  const renderItem = (item: NoteChecklistItem) => {
    const cancelled = item.status === 'cancelled';
    const checked = itemIsChecked(item);
    const classNames = ['task-checklist-sheet__item'];
    if (cancelled) classNames.push('is-cancelled');
    else if (checked) classNames.push('is-checked');
    // Open and done speak for themselves; In progress, Deferred and the like need their word.
    const stateLabel = !checked && item.status !== 'open' && item.status !== 'done' ? TASK_STATUS_LABELS[item.status] : null;
    return (
      <li key={item.index}>
        <label className={classNames.join(' ')}>
          <input
            type="checkbox"
            checked={checked}
            disabled={cancelled}
            onChange={(event) => tick(item.index, event.target.checked)}
          />
          <span className="task-checklist-sheet__item-text">{withoutHiddenMarkup(item.text).trim() || BLANK_ITEM_TEXT}</span>
          {stateLabel && <span className="task-checklist-sheet__item-state">{stateLabel}</span>}
        </label>
      </li>
    );
  };

  const renderChecklist = () => {
    if (!checklist) return null;
    if (checklist.items.length === 0) return <p className="task-checklist-sheet__hint">This task has no checklist now.</p>;
    const countedItems = checklist.items.filter((item) => item.status !== 'cancelled');
    const checkedCount = countedItems.filter(itemIsChecked).length;
    const everyItemSaved = pendingTicks.length === 0
      && checklist.progress.total > 0 && checklist.progress.done === checklist.progress.total;
    const followUpLabel = followUpChoiceLabel(task.status, task.handoff);
    return (
      <>
        <p className="task-checklist-sheet__summary" role="status">{checkedCount} of {countedItems.length} done</p>
        <ul className="task-checklist-sheet__items">{checklist.items.map(renderItem)}</ul>
        {everyItemSaved && !isFinishedTask(task) && (
          <section className="task-checklist-sheet__finish" aria-label="Finish this task">
            <p>Every item is checked. The task is still open.</p>
            <div className="task-checklist-sheet__finish-actions">
              <button type="button" className="btn btn--primary" onClick={() => closeThen(onMarkDone)}>Mark done</button>
              {followUpLabel && (
                <button type="button" className="btn" onClick={() => closeThen(onFinishWithFollowUp)}>{followUpLabel}</button>
              )}
            </div>
          </section>
        )}
      </>
    );
  };

  return (
    <Dialog
      open
      onClose={onClose}
      sheet
      size="sm"
      className="task-checklist-sheet"
      title={`Checklist: ${title}`}
      actions={(
        <>
          <button type="button" className="btn" onClick={onClose}>Close</button>
          <button type="button" className="btn" onClick={() => { void openTask(); }}>Open task</button>
        </>
      )}
    >
      {state.phase === 'loading' && <p className="task-checklist-sheet__hint">Reading the checklist…</p>}
      {state.phase === 'pin_locked' && (
        <p className="task-checklist-sheet__hint">This task is locked, so its checklist cannot be shown here.</p>
      )}
      {state.phase === 'unsaved_edits' && (
        <p className="task-checklist-sheet__hint">
          Text you typed in this task could not be saved. Open the task and restore or discard it, then tick items here.
        </p>
      )}
      {state.loadError && <DescribedErrorMessage prefix="Could not read the checklist: " error={state.loadError} />}
      {notice?.kind === 'changed_elsewhere' && (
        <p className="task-checklist-sheet__notice" role="alert">
          This checklist changed elsewhere, so your last tick was not saved. Here it is now; tick again if needed.
        </p>
      )}
      {notice?.kind === 'not_saved' && <DescribedErrorMessage prefix="The tick was not saved: " error={notice.error} />}
      {renderChecklist()}
    </Dialog>
  );
}
