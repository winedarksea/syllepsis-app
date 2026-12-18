// Tasks: task_list, completion_log, set_note_workflow_status and undo_task_reopening, mirroring
// core's app::tasks (entry.rs, completion_log.rs, status_dates.rs, reopening_undo.rs). The mock book
// has no hidden notes, so every live note passes the visibility filter except an archived one,
// which only the completion log asked to include archived tasks lists.
import { checklistSummary } from '../checklist.js';
import { buildMockBookConfig } from './bookConfig.js';

const MILLISECONDS_PER_DAY = 24 * 60 * 60 * 1000;
// core NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS
const TITLE_FALLBACK_MAX_CHARS = 120;
// Same shape as core's LEADING_LINE_MARKUP_RE.
const LEADING_LINE_MARKUP = /^(?:#{1,6}\s+|[\s>]*(?:(?:[-*+]|\d+[.)])\s+)?(?:\[.\](?:\s+|$))?)/;

const nowIso = () => new Date().toISOString();
export const isFinishedStatus = (status) => status === 'done' || status === 'cancelled';

function noteIsTask(note) {
  return note.metadata.classification.kind === 'todo' || !!note.metadata.status;
}

function taskTitle(note) {
  const title = note.title.trim();
  if (title || note.pin_locked) return title;
  const firstLine = note.body.split('\n')
    .map((line) => line.replace(LEADING_LINE_MARKUP, '').trim())
    .find((line) => line);
  return Array.from(firstLine ?? '').slice(0, TITLE_FALLBACK_MAX_CHARS).join('');
}

function agedOut(status, completed, todayDate, todoArchiveDays) {
  if (!isFinishedStatus(status) || !completed) return false;
  const ageDays = Math.floor((Date.parse(todayDate) - Date.parse(completed)) / MILLISECONDS_PER_DAY);
  return ageDays >= todoArchiveDays;
}

export function taskEntryFromNote(note, todayDate, todoArchiveDays) {
  const { dates, classification, status } = note.metadata;
  const completed = dates.completed?.date ?? null;
  const checklist = note.pin_locked ? null : checklistSummary(note.body);
  const handoff = note.pin_locked ? undefined : note.metadata.handoff;
  return {
    id: note.id,
    title: taskTitle(note),
    status: status ?? null,
    kind: classification.kind,
    priority: classification.priority,
    starred: classification.starred,
    categories: note.categories,
    scheduled: dates.scheduled?.date ?? null,
    started: dates.started?.date ?? null,
    due: dates.due?.date ?? null,
    completed,
    updated: dates.updated,
    progress: checklist && { done: checklist.done, total: checklist.total },
    next_open_item: checklist?.next_open_item ?? null,
    handoff: handoff?.handed_off_to?.at(-1) ?? null,
    continues: handoff?.continues ?? null,
    aged_out: agedOut(status, completed, todayDate, todoArchiveDays),
    ...(note.metadata.lifecycle?.archived ? { archived: true } : {}),
  };
}

const visibleNotes = (state, includeArchived = false) =>
  state.liveNotes().filter((note) => includeArchived || !note.metadata.lifecycle?.archived);

function taskList(state, todayDate, scope, includeArchived = false) {
  const todoArchiveDays = buildMockBookConfig(state.book().info.book_id).cleanup.todo_archive_days;
  return visibleNotes(state, includeArchived)
    .filter((note) => scope === 'all_notes' || noteIsTask(note))
    .map((note) => taskEntryFromNote(note, todayDate, todoArchiveDays))
    .sort((left, right) => Date.parse(right.updated) - Date.parse(left.updated));
}

const byTitle = (left, right) => left.title.toLowerCase().localeCompare(right.title.toLowerCase());

function completionLog(tasks) {
  const doneByDay = new Map();
  const log = { days: [], done_without_date: [], cancelled: [] };
  for (const task of tasks) {
    if (task.status === 'done' && task.completed) doneByDay.set(task.completed, [...(doneByDay.get(task.completed) ?? []), task]);
    else if (task.status === 'done') log.done_without_date.push(task);
    else if (task.status === 'cancelled') log.cancelled.push(task);
  }
  log.days = [...doneByDay.keys()].sort().reverse().map((date) => ({ date, tasks: doneByDay.get(date).sort(byTitle) }));
  log.done_without_date.sort(byTitle);
  log.cancelled.sort((left, right) => (right.completed ?? '').localeCompare(left.completed ?? '') || byTitle(left, right));
  return log;
}

/** core tasks::history::build_task_history, over the events recorded by the functions below. */
function taskHistory(notes) {
  const eventsByDay = new Map();
  for (const note of notes) {
    for (const { event, on, follow_up_id } of note.metadata.task_history ?? []) {
      const entry = { note_id: note.id, title: note.title, event, follow_up_id, ...(note.metadata.lifecycle?.archived ? { archived: true } : {}) };
      eventsByDay.set(on, [...(eventsByDay.get(on) ?? []), entry]);
    }
  }
  return [...eventsByDay.keys()].sort().reverse().map((date) => ({ date, events: eventsByDay.get(date).sort(byTitle) }));
}

export function withTaskEvent(metadata, event) {
  return { ...metadata, task_history: [...(metadata.task_history ?? []), event] };
}

/**
 * core tasks::status_dates::record_task_finish_or_reopening: a finish or reopening joins the task's
 * history; a task leaving Done/Cancelled also loses its completion day, and its latest handoff
 * record is marked as reopened after.
 */
export function recordTaskFinishOrReopening(previousStatus, changedMetadata, todayDate) {
  const nextStatus = changedMetadata.status;
  if ((previousStatus ?? null) === (nextStatus ?? null)) return changedMetadata;
  if (isFinishedStatus(nextStatus)) return withTaskEvent(changedMetadata, { event: nextStatus, on: todayDate });
  if (!isFinishedStatus(previousStatus)) return changedMetadata;
  const metadata = withTaskEvent(changedMetadata, { event: 'reopened', on: todayDate });
  const dates = { ...metadata.dates };
  delete dates.completed;
  const records = metadata.handoff?.handed_off_to ?? [];
  if (records.length === 0) return { ...metadata, dates };
  const handed_off_to = [...records.slice(0, -1), { ...records.at(-1), reopened: true }];
  return { ...metadata, dates, handoff: { ...metadata.handoff, handed_off_to } };
}

/** core tasks::status_dates::apply_workflow_status_change. */
export function applyWorkflowStatusChange(metadata, nextStatus, todayDate) {
  const dates = { ...metadata.dates, updated: nowIso() };
  if (nextStatus === 'active' && !dates.started) dates.started = { date: todayDate };
  if (isFinishedStatus(nextStatus) && !dates.completed) dates.completed = { date: todayDate };
  return recordTaskFinishOrReopening(metadata.status, { ...metadata, status: nextStatus || undefined, dates }, todayDate);
}

// core tasks::reopening_undo: the status fields a status change can move, captured before and
// after a reopening; Undo restores the first only while the note still holds exactly the second.
const taskStatusFields = ({ status, dates, task_history, handoff }) => JSON.stringify({
  status: status ?? null, completed: dates.completed ?? null, started: dates.started ?? null,
  task_history: task_history ?? [], handoff: handoff ?? null,
});

function setWorkflowStatusReportingReopening(state, reopeningUndos, { id, status, todayDate }) {
  const note = state.noteById(id);
  const saved = state.storeNote({ ...note, metadata: applyWorkflowStatusChange(note.metadata, status, todayDate) });
  if (!isFinishedStatus(note.metadata.status) || isFinishedStatus(status)) return { note: saved };
  reopeningUndos.issued += 1;
  const token = `reopening-${reopeningUndos.issued}`;
  reopeningUndos.byToken.set(token, { noteId: id, before: note.metadata, after: taskStatusFields(saved.metadata) });
  return { note: saved, reopening_undo_token: token };
}

function undoTaskReopening(state, reopeningUndos, { noteId, token }) {
  const reopening = reopeningUndos.byToken.get(token);
  reopeningUndos.byToken.delete(token);
  if (reopening?.noteId !== noteId) throw new Error('conflict: reopening undo unavailable: this reopening can no longer be undone, so the task was left as it is');
  const note = state.noteById(noteId);
  if (taskStatusFields(note.metadata) !== reopening.after) {
    throw new Error(`conflict: reopened task changed: '${note.title}' changed after it was reopened, so it was left as it is`);
  }
  const { status, task_history, handoff, dates: { completed, started } } = reopening.before;
  const dates = { ...note.metadata.dates, completed, started, updated: nowIso() };
  return state.storeNote({ ...note, metadata: { ...note.metadata, status, task_history, handoff, dates } });
}

export function taskHandlers(state) {
  const reopeningUndos = { byToken: new Map(), issued: 0 };
  return {
    task_list: ({ todayDate, scope }) => taskList(state, todayDate, scope ?? 'tasks'),
    completion_log: ({ todayDate, includeArchived }) => ({
      ...completionLog(taskList(state, todayDate, 'tasks', includeArchived)),
      history: taskHistory(visibleNotes(state, includeArchived)),
    }),
    set_note_workflow_status: (args) => setWorkflowStatusReportingReopening(state, reopeningUndos, args),
    undo_task_reopening: (args) => undoTaskReopening(state, reopeningUndos, args),
  };
}
