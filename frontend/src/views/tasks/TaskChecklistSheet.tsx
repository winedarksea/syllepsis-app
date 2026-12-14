// Phone board: the card's "2/3" opens this read-only sheet of what is still unchecked, so a glance
// at the checklist does not need the editor. The items come from the stored body through the same
// helper FinishTaskDialog uses; ticking them stays in the editor ("Open task").

import { useEffect, useState } from 'react';
import { Dialog } from '../../components/Dialog';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { api } from '../../lib/api';
import { openChecklistItemTexts } from '../../lib/checklistProgress';
import { describeError, type DescribedError } from '../../lib/describeError';
import type { TaskEntry } from '../../types';
import { taskDisplayTitle } from './taskModel';

type ChecklistLoad =
  | { state: 'loading' }
  | { state: 'locked' }
  | { state: 'failed'; error: DescribedError }
  | { state: 'loaded'; openItems: string[] };

interface TaskChecklistSheetProps {
  task: TaskEntry;
  onClose: () => void;
  onOpenTask: () => void;
}

/** Mount only while open: the stored body is read once per opening. */
export function TaskChecklistSheet({ task, onClose, onOpenTask }: TaskChecklistSheetProps) {
  const [load, setLoad] = useState<ChecklistLoad>({ state: 'loading' });
  useEffect(() => {
    let current = true;
    api.getNote(task.id).then(
      (note) => {
        if (!current) return;
        setLoad(note.pin_locked ? { state: 'locked' } : { state: 'loaded', openItems: openChecklistItemTexts(note.body) });
      },
      (error: unknown) => {
        if (current) setLoad({ state: 'failed', error: describeError(error) });
      },
    );
    return () => { current = false; };
  }, [task.id]);

  const progress = task.progress;
  const renderBody = () => {
    switch (load.state) {
      case 'loading':
        return <p className="task-checklist-sheet__hint">Reading the checklist…</p>;
      case 'locked':
        return <p className="task-checklist-sheet__hint">This task is locked. Unlock it to see its items.</p>;
      case 'failed':
        return <DescribedErrorMessage prefix="Could not read the checklist: " error={load.error} />;
      case 'loaded':
        return load.openItems.length > 0 ? (
          <>
            <h3 className="task-checklist-sheet__label">Still open</h3>
            <ul className="task-checklist-sheet__items">
              {load.openItems.map((item, index) => <li key={index}>{item}</li>)}
            </ul>
          </>
        ) : <p className="task-checklist-sheet__hint">Every item is checked.</p>;
    }
  };

  return (
    <Dialog
      open
      onClose={onClose}
      sheet
      size="sm"
      className="task-checklist-sheet"
      title={`Checklist: ${taskDisplayTitle(task)}`}
      actions={(
        <>
          <button type="button" className="btn" onClick={onClose}>Close</button>
          <button type="button" className="btn btn--primary" onClick={() => { onClose(); onOpenTask(); }}>Open task</button>
        </>
      )}
    >
      {progress && <p className="task-checklist-sheet__summary">{progress.done} of {progress.total} done</p>}
      {renderBody()}
    </Dialog>
  );
}
