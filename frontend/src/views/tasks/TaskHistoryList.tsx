// The log's History: what happened to every task, by day, including tasks reopened since, which the
// completion log drops. One row per task and day ("Done · Handed off · Reopened").

import { formatDateTime } from '../../lib/formatDate';
import { ArchivedTaskTag } from '../book/ArchivedTaskTag';
import type { TaskHistoryDay, TaskHistoryEntry, TaskHistoryEventKind } from '../../types';
import { openLinkedTask } from './openLinkedTask';
import { taskDisplayTitle } from './taskModel';

const TASK_HISTORY_EVENT_LABELS: Record<TaskHistoryEventKind, string> = {
  done: 'Done',
  cancelled: 'Cancelled',
  handed_off: 'Handed off',
  reopened: 'Reopened',
};

interface TaskHistoryRow {
  noteId: string;
  title: string;
  /** Listed because the log includes archived tasks. */
  archived: boolean;
  events: TaskHistoryEntry[];
}

function rowsOfDay(day: TaskHistoryDay): TaskHistoryRow[] {
  const rowsByNote = new Map<string, TaskHistoryRow>();
  for (const event of day.events) {
    const row = rowsByNote.get(event.note_id)
      ?? { noteId: event.note_id, title: taskDisplayTitle(event), archived: event.archived === true, events: [] };
    row.events.push(event);
    rowsByNote.set(event.note_id, row);
  }
  return [...rowsByNote.values()];
}

export function TaskHistoryList({ history, onOpenNote }: {
  history: readonly TaskHistoryDay[];
  onOpenNote: (noteId: string) => void;
}) {
  if (history.length === 0) return <p className="bv-completion-log__empty">No task has been finished yet.</p>;
  return history.map((day) => (
    <section key={day.date} className="bv-completion-log__day">
      <h3 className="bv-completion-log__day-title">
        <time dateTime={day.date}>{formatDateTime(day.date, 'day')}</time>
      </h3>
      <ul className="bv-completion-log__rows">
        {rowsOfDay(day).map((row) => {
          const followUpIds = [...new Set(row.events.flatMap((event) => event.follow_up_id ?? []))];
          return (
            <li key={row.noteId} className="list-row">
              <button type="button" className="list-row__body" onClick={() => onOpenNote(row.noteId)}>
                <span className="list-row__title">{row.title}</span>
                {row.archived && <ArchivedTaskTag />}
                <span className="list-row__meta-line">
                  {row.events.map((event) => TASK_HISTORY_EVENT_LABELS[event.event]).join(' · ')}
                </span>
              </button>
              {followUpIds.length > 0 && (
                <div className="task-handoff-lines">
                  {followUpIds.map((followUpId, index) => (
                    <button
                      key={followUpId}
                      type="button"
                      className="btn btn--ghost btn--sm task-handoff-lines__link"
                      aria-label={`Open follow-up ${followUpIds.length > 1 ? `${index + 1} ` : ''}of ${row.title}`}
                      onClick={() => { void openLinkedTask(followUpId, 'follow-up', onOpenNote); }}
                    >
                      Open follow-up{followUpIds.length > 1 ? ` ${index + 1}` : ''}
                    </button>
                  ))}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  ));
}
