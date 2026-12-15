// Ticking one checklist item, mirroring core app::tasks::checklist_ticking: by index, refused when
// the checklist changed since it was read, and never changing the task's status.
import { bodyWithItemChecked, noteChecklist } from '../checklist.js';

const nowIso = () => new Date().toISOString();

function noteWithReadableChecklist(state, noteId) {
  const note = state.noteById(noteId);
  if (note.pin_locked) throw new Error('the checklist of a PIN-locked note cannot be read or ticked; unlock the note first');
  return note;
}

/** The command's rejections are objects (ChecklistCommandError), not message strings. */
function tickRefusal(message) {
  return { kind: 'failed', message };
}

function setChecklistItemChecked(state, { noteId, itemIndex, checked, expectedRevision }) {
  let note;
  try {
    note = noteWithReadableChecklist(state, noteId);
  } catch (error) {
    throw tickRefusal(error.message);
  }
  if ((note.metadata.lifecycle?.lock ?? 'none') !== 'none') {
    throw tickRefusal(`'${note.title}' is locked, so its checklist cannot be ticked; remove the lock, or edit it through a proposal`);
  }
  const current = noteChecklist(note);
  if (current.revision !== expectedRevision) {
    throw {
      kind: 'stale_checklist',
      message: 'the checklist changed since it was read, so nothing was ticked; check it and try again',
      current_checklist: current,
    };
  }
  const item = current.items[itemIndex];
  if (!item) throw tickRefusal(`this checklist has no item ${itemIndex}`);
  if (item.status === 'cancelled') throw tickRefusal('a cancelled checklist item cannot be ticked; reopen it in the note first');
  if ((item.status === 'done') === checked) return { note, checklist: current };

  const body = bodyWithItemChecked(note.body, itemIndex, checked);
  const saved = state.storeNote({
    ...note, body, baseline_body: body,
    metadata: { ...note.metadata, dates: { ...note.metadata.dates, updated: nowIso() } },
  });
  return { note: saved, checklist: noteChecklist(saved) };
}

export function checklistHandlers(state) {
  return {
    note_checklist: ({ noteId }) => noteChecklist(noteWithReadableChecklist(state, noteId)),
    set_checklist_item_checked: (args) => setChecklistItemChecked(state, args),
  };
}
