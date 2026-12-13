// Tasks: task_list, completion_log and set_note_workflow_status, mirroring core's app::tasks
// (entry.rs, completion_log.rs, status_dates.rs). The mock book has no hidden notes, so every
// live note passes the visibility filter.
import { buildMockBookConfig } from './bookConfig.js';

const MILLISECONDS_PER_DAY = 24 * 60 * 60 * 1000;
// core NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS
const TITLE_FALLBACK_MAX_CHARS = 120;
// Same shapes as core's LEADING_LINE_MARKUP_RE and CHECKLIST_ITEM_RE (no code masking: the
// fixture bodies have no checklist examples inside code).
const LEADING_LINE_MARKUP = /^(?:#{1,6}\s+|[\s>]*(?:(?:[-*+]|\d+[.)])\s+)?(?:\[.\](?:\s+|$))?)/;
const CHECKLIST_ITEM = /^[\s>]*(?:[-*+]|\d+[.)])\s+\[(.)\](?:\s|$)/;
const DONE_MARKERS = new Set(['x', 'X']);
const COUNTED_OPEN_MARKERS = new Set([' ', '/', '?', '>']);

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

function checklistProgress(body) {
  let done = 0;
  let total = 0;
  for (const line of body.split('\n')) {
    const marker = CHECKLIST_ITEM.exec(line)?.[1];
    if (DONE_MARKERS.has(marker)) { done += 1; total += 1; } else if (COUNTED_OPEN_MARKERS.has(marker)) total += 1;
  }
  return total > 0 ? { done, total } : null;
}

function agedOut(status, completed, todayDate, todoArchiveDays) {
  if (!isFinishedStatus(status) || !completed) return false;
  const ageDays = Math.floor((Date.parse(todayDate) - Date.parse(completed)) / MILLISECONDS_PER_DAY);
  return ageDays >= todoArchiveDays;
}

export function taskEntryFromNote(note, todayDate, todoArchiveDays) {
  const { dates, classification, status } = note.metadata;
  const completed = dates.completed?.date ?? null;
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
    progress: note.pin_locked ? null : checklistProgress(note.body),
    aged_out: agedOut(status, completed, todayDate, todoArchiveDays),
  };
}

function taskList(state, todayDate, scope) {
  const todoArchiveDays = buildMockBookConfig(state.book().info.book_id).cleanup.todo_archive_days;
  return state.liveNotes()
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

/** core tasks::status_dates::apply_workflow_status_change. */
export function applyWorkflowStatusChange(metadata, nextStatus, todayDate) {
  const dates = { ...metadata.dates, updated: nowIso() };
  if (nextStatus === 'active' && !dates.started) dates.started = { date: todayDate };
  if (isFinishedStatus(nextStatus)) {
    if (!dates.completed) dates.completed = { date: todayDate };
  } else if (isFinishedStatus(metadata.status)) {
    delete dates.completed;
  }
  return { ...metadata, status: nextStatus || undefined, dates };
}

export function taskHandlers(state) {
  return {
    task_list: ({ todayDate, scope }) => taskList(state, todayDate, scope ?? 'tasks'),
    completion_log: ({ todayDate }) => completionLog(taskList(state, todayDate, 'tasks')),
    set_note_workflow_status: ({ id, status, todayDate }) => {
      const note = state.noteById(id);
      return state.storeNote({ ...note, metadata: applyWorkflowStatusChange(note.metadata, status, todayDate) });
    },
  };
}
