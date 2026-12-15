// What a finished task handed on, and what a follow-up started from, each with a link to the other
// side. Shown under a task's row, card and completion-log entry and in the editor's property strip.
// Renders nothing for a task without a record. The links are siblings of the row's open button,
// never inside it.

import type { NoteStatus, TaskContinuationRecord, TaskHandoffRecord } from '../../types';
import { continuationLineText, handoffLineText } from './taskHandoff';
import { openLinkedTask } from './openLinkedTask';
import './TaskHandoffLines.css';

interface TaskHandoffLinesProps {
  taskTitle: string;
  status: NoteStatus | null | undefined;
  handoff: TaskHandoffRecord | null | undefined;
  continues: TaskContinuationRecord | null | undefined;
  onOpenNote: (noteId: string) => void;
}

export function TaskHandoffLines({ taskTitle, status, handoff, continues, onOpenNote }: TaskHandoffLinesProps) {
  if (!handoff && !continues) return null;
  return (
    <div className="task-handoff-lines">
      {continues && (
        <p className="task-handoff-lines__line">
          <span>{continuationLineText(continues)}</span>
          <button
            type="button"
            className="btn btn--ghost btn--sm task-handoff-lines__link"
            aria-label={`Open original of ${taskTitle}`}
            onClick={() => { void openLinkedTask(continues.original_id, 'original task', onOpenNote); }}
          >
            Open original
          </button>
        </p>
      )}
      {handoff && (
        <p className="task-handoff-lines__line">
          <span>{handoffLineText(status, handoff)}</span>
          <button
            type="button"
            className="btn btn--ghost btn--sm task-handoff-lines__link"
            aria-label={`Open follow-up of ${taskTitle}`}
            onClick={() => { void openLinkedTask(handoff.follow_up_id, 'follow-up', onOpenNote); }}
          >
            Open follow-up
          </button>
        </p>
      )}
    </div>
  );
}
