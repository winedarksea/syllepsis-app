// Completion log (Book View's menu, Tasks' view menu): finished tasks grouped by the day they were completed, newest day
// first, then done tasks with no completion date, then cancelled work on its own. Read-only: a
// row opens its note; statuses change in Tasks. Reopening a task clears its completion date, so
// "Completed" lists only work that is complete now; "History" keeps every finish, handoff and
// reopening (TaskHistoryList). "Include archived" (off by default, for this visit only, like the
// Notebox's) adds archived tasks, tagged: archiving is how finished work is usually cleared away.

import { useEffect, useState, type ReactNode } from 'react';
import { DescribedErrorMessage } from '../../components/DescribedErrorMessage';
import { SegmentedChoice } from '../../components/SegmentedChoice';
import { api } from '../../lib/api';
import { describeError, type DescribedError } from '../../lib/describeError';
import { formatDateTime } from '../../lib/formatDate';
import type { CompletionLog as CompletionLogData, TaskEntry } from '../../types';
import { TaskHandoffLines } from '../tasks/TaskHandoffLines';
import { TaskHistoryList } from '../tasks/TaskHistoryList';
import { taskDisplayTitle } from '../tasks/taskModel';
import { ArchivedTaskTag } from './ArchivedTaskTag';
import './BookArrange.css';

const COMPLETION_LOG_GROUP_LABELS = {
  doneWithoutDate: 'Done, date not recorded',
  cancelled: 'Cancelled',
} as const;

type CompletionLogListing = 'completed' | 'history';

const COMPLETION_LOG_LISTINGS: { value: CompletionLogListing; label: string }[] = [
  { value: 'completed', label: 'Completed' },
  { value: 'history', label: 'History' },
];

const COMPLETION_LOG_INTROS: Record<CompletionLogListing, string> = {
  completed: 'Currently completed tasks, newest first. Reopening a task takes it off this list.',
  history: 'Every finish, handoff and reopening, newest day first. Deleting a task removes its history.',
};

type CompletionLogLoad =
  | { status: 'loading' }
  | { status: 'failed'; error: DescribedError }
  | { status: 'ready'; log: CompletionLogData };

export function CompletionLog({ onOpenNote }: { onOpenNote: (noteId: string) => void }) {
  const [load, setLoad] = useState<CompletionLogLoad>({ status: 'loading' });
  const [listing, setListing] = useState<CompletionLogListing>('completed');
  const [includeArchived, setIncludeArchived] = useState(false);
  // The shown log stays while the toggle rereads, so the toggle (and its focus) stays put.
  useEffect(() => {
    let cancelled = false;
    api.completionLog(undefined, includeArchived)
      .then((log) => { if (!cancelled) setLoad({ status: 'ready', log }); })
      .catch((error: unknown) => { if (!cancelled) setLoad({ status: 'failed', error: describeError(error) }); });
    return () => { cancelled = true; };
  }, [includeArchived]);

  if (load.status === 'loading') return <div className="bv-state" role="status">Loading completion log…</div>;
  return (
    <section className="bv-completion-log list-row-column" aria-label="Completion log">
      <SegmentedChoice
        className="bv-completion-log__listing"
        label="Show"
        labelHidden
        options={COMPLETION_LOG_LISTINGS}
        value={listing}
        onChange={setListing}
      />
      <label className="bv-completion-log__include-archived">
        <input
          type="checkbox"
          checked={includeArchived}
          onChange={(event) => setIncludeArchived(event.target.checked)}
        />
        Include archived
      </label>
      <p className="bv-completion-log__intro">{COMPLETION_LOG_INTROS[listing]}</p>
      {load.status === 'failed' && <DescribedErrorMessage className="bv-state bv-error" error={load.error} />}
      {load.status === 'ready' && (listing === 'history'
        ? <TaskHistoryList history={load.log.history} onOpenNote={onOpenNote} />
        : <CompletedTasks log={load.log} onOpenNote={onOpenNote} />)}
    </section>
  );
}

function CompletedTasks({ log, onOpenNote }: { log: CompletionLogData; onOpenNote: (noteId: string) => void }) {
  const { days, done_without_date: doneWithoutDate, cancelled } = log;
  const nothingFinished = days.length === 0 && doneWithoutDate.length === 0 && cancelled.length === 0;
  return (
    <>
      {nothingFinished && <p className="bv-completion-log__empty">No tasks are completed right now.</p>}
      {days.map((day) => (
        <CompletionLogGroup
          key={day.date}
          title={<time dateTime={day.date}>{formatDateTime(day.date, 'day')}</time>}
          tasks={day.tasks}
          onOpenNote={onOpenNote}
        />
      ))}
      {doneWithoutDate.length > 0 && (
        <CompletionLogGroup title={COMPLETION_LOG_GROUP_LABELS.doneWithoutDate} tasks={doneWithoutDate} onOpenNote={onOpenNote} />
      )}
      {cancelled.length > 0 && (
        <CompletionLogGroup
          title={COMPLETION_LOG_GROUP_LABELS.cancelled}
          tasks={cancelled}
          showCompletionDate
          onOpenNote={onOpenNote}
        />
      )}
    </>
  );
}

function CompletionLogGroup({ title, tasks, showCompletionDate = false, onOpenNote }: {
  title: ReactNode;
  tasks: TaskEntry[];
  /** Cancelled rows span many days, so each shows its own date. */
  showCompletionDate?: boolean;
  onOpenNote: (noteId: string) => void;
}) {
  return (
    <section className="bv-completion-log__day">
      <h3 className="bv-completion-log__day-title">{title}</h3>
      <ul className="bv-completion-log__rows">
        {tasks.map((task) => (
          <li key={task.id} className="list-row">
            <button type="button" className="list-row__body" onClick={() => onOpenNote(task.id)}>
              <span className="list-row__title">{taskDisplayTitle(task)}</span>
              {task.archived && <ArchivedTaskTag />}
              {showCompletionDate && task.completed && (
                <span className="list-row__meta-line">
                  <time className="list-row__date" dateTime={task.completed}>{formatDateTime(task.completed, 'day')}</time>
                </span>
              )}
            </button>
            <TaskHandoffLines
              taskTitle={taskDisplayTitle(task)}
              status={task.status}
              handoff={task.handoff}
              continues={task.continues}
              onOpenNote={onOpenNote}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}
