// The editor's status-to-dates rules (twin of core `tasks::status_dates`). These cases used to run
// through Details' status chips; status now lives in the property strip, whose tests cover the
// wiring, so the rules are checked here directly.
import { describe, expect, it } from 'vitest';
import type { FlexDate, NoteDto, NoteStatus } from '../types';
import { noteIsTask, noteWithWorkflowStatus } from './taskStatusDates';

const TODAY = '2026-06-30';
const EARLIER_FINISH_DAY = '2026-05-01';

function noteDto(status?: NoteStatus, dates: { started?: FlexDate; completed?: FlexDate } = {}): NoteDto {
  return {
    id: 'note-1', type: 'note', title: 'Task One', summary: '', body: '', categories: [], sorted: false,
    metadata: {
      status,
      classification: {
        kind: 'note', basis: 'none', checkability: 'none', stability: 'evolving', priority: 'standard',
        starred: false, stylistic_elements: [],
      },
      dates: { created: '2026-06-01T00:00:00Z', updated: '2026-06-01T00:00:00Z', ...dates },
      authorship: {}, packs: {}, kanban: {},
    },
  };
}

describe('noteWithWorkflowStatus', () => {
  it('stamps the started date when a task becomes active', () => {
    const updated = noteWithWorkflowStatus(noteDto(), 'active', TODAY);
    expect(updated.metadata.status).toBe('active');
    expect(updated.metadata.dates.started).toEqual({ date: TODAY });
    expect(updated.metadata.dates.completed).toBeUndefined();
  });

  it('stamps completed on Done without replacing an existing date', () => {
    expect(noteWithWorkflowStatus(noteDto(), 'done', TODAY).metadata.dates.completed).toEqual({ date: TODAY });
    const reDone = noteWithWorkflowStatus(noteDto('open', { completed: { date: EARLIER_FINISH_DAY } }), 'done', TODAY);
    expect(reDone.metadata.dates.completed).toEqual({ date: EARLIER_FINISH_DAY });
  });

  // Mirrors the board's status command, so an editor-cancelled task is dated and can age out.
  it('stamps completed on Cancelled', () => {
    expect(noteWithWorkflowStatus(noteDto(), 'cancelled', TODAY).metadata.dates.completed).toEqual({ date: TODAY });
  });

  it('keeps the first finish day moving from Done to Cancelled', () => {
    const updated = noteWithWorkflowStatus(noteDto('done', { completed: { date: EARLIER_FINISH_DAY } }), 'cancelled', TODAY);
    expect(updated.metadata.dates.completed).toEqual({ date: EARLIER_FINISH_DAY });
  });

  // update_note clears it on disk; the editor's copy must drop it too or the next save restores it.
  it('clears completed when a finished task is reopened or its status removed', () => {
    const finished = noteDto('cancelled', { completed: { date: EARLIER_FINISH_DAY } });
    expect(noteWithWorkflowStatus(finished, 'open', TODAY).metadata.dates.completed).toBeUndefined();
    const cleared = noteWithWorkflowStatus(finished, undefined, TODAY);
    expect(cleared.metadata.status).toBeUndefined();
    expect(cleared.metadata.dates.completed).toBeUndefined();
  });

  it('does not change the note it was given', () => {
    const original = noteDto();
    noteWithWorkflowStatus(original, 'done', TODAY);
    expect(original.metadata.status).toBeUndefined();
    expect(original.metadata.dates.completed).toBeUndefined();
  });
});

describe('noteIsTask', () => {
  it('counts a to-do or any note with a status, like core note_is_task', () => {
    expect(noteIsTask(noteDto())).toBe(false);
    expect(noteIsTask(noteDto('deferred'))).toBe(true);
    const todo = noteDto();
    todo.metadata.classification.kind = 'todo';
    expect(noteIsTask(todo)).toBe(true);
  });
});
