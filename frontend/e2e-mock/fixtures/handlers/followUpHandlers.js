// finish_task_with_follow_up, mirroring core app::tasks::follow_up: write the follow-up first,
// then close the original; a follow-up already holding the request's ulid (a retry) is reused,
// never duplicated. Scenarios arm failures with state.failNextWrite(FOLLOW_UP_FAULTS.*).
// Both notes get their handoff record in the same write (core app::tasks::handoff_record). The body
// rule is restated here rather than imported from src/lib: that module imports without file
// extensions, which the Node-run backend tests cannot resolve.
import { buildNoteLinkUrl, noteLinkMarkdown } from '../../../src/lib/noteLinks.ts';
import { checklistProgress, openChecklistItemTexts } from '../checklist.js';
import { FOLLOW_UP_FAULTS } from '../followUpFaults.js';
import { noteIdTitleSlug } from '../noteFactory.js';
import { newBlankNote } from './noteHandlers.js';
import { applyWorkflowStatusChange, withTaskEvent } from './taskHandlers.js';

// core FOLLOW_UP_LINK_BACK_PREFIX and the follow-up's checkbox.
const FOLLOW_UP_LINK_BACK_PREFIX = 'Follow-up to ';
const OPEN_CHECKLIST_ITEM_PREFIX = '- [ ] ';

const ULID_PATTERN = /^[0-9abcdefghjkmnpqrstvwxyz]{26}$/;

/** The note whose id ends in `ulid` (ids resolve on their ulid tail, whatever the slug). */
function noteWithUlid(state, ulid) {
  return state.liveNotes().find((note) => note.id.endsWith(`-${ulid}`)) ?? null;
}

/** core follow_up_body. */
function followUpBody(items, originalLinkLabel, originalId) {
  const checklist = items.map((item) => `${OPEN_CHECKLIST_ITEM_PREFIX}${item}\n`).join('');
  return `${checklist}\n${FOLLOW_UP_LINK_BACK_PREFIX}${noteLinkMarkdown(originalLinkLabel, originalId)}\n`;
}

function singleLineItems(items) {
  if (items.some((item) => /[\r\n]/.test(item.trim()))) throw new Error('a follow-up item cannot span several lines');
  return items.map((item) => item.trim()).filter(Boolean);
}

/** core refuse_items_no_longer_open_in: each carried item must still be open, counted. */
function refuseItemsNoLongerOpen(original, carriedItems) {
  const openItems = openChecklistItemTexts(original.body);
  for (const carried of carriedItems) {
    const index = openItems.indexOf(carried);
    if (index < 0) throw new Error(`'${carried}' is no longer an unchecked item of this task, so nothing was changed`);
    openItems.splice(index, 1);
  }
}

/** core handoff_record_for_original: copied and new counts are the saved follow-up's own. */
function handoffRecord(original, followUp, carriedItems, newItems, todayDate, linksSavedOnly) {
  const { copied_count, new_count } = followUp.metadata.handoff.continues;
  if (!linksSavedOnly && (carriedItems.length !== copied_count || newItems.length !== new_count)) {
    throw new Error('conflict: the follow-up was already saved with different items, so the task was left open; open the follow-up to change it, then mark the task done');
  }
  const leftBehind = openChecklistItemTexts(original.body);
  for (const carried of carriedItems) {
    const index = leftBehind.indexOf(carried);
    if (index >= 0) leftBehind.splice(index, 1);
  }
  return {
    follow_up_id: followUp.id, handed_off_on: todayDate, completed_count: checklistProgress(original.body).done,
    carried_count: copied_count, new_count, left_behind_count: leftBehind.length,
  };
}

function newFollowUpNote(request, original, ulid, carriedItems, newItems) {
  refuseItemsNoLongerOpen(original, carriedItems);
  const items = [...carriedItems, ...newItems];
  if (items.length === 0) throw new Error('choose at least one item for the follow-up');
  const title = request.follow_up_title.trim();
  const id = title ? `note-${noteIdTitleSlug(title)}-${ulid}` : `note-${ulid}`;
  const followUp = newBlankNote(id, 'note', title, 'todo');
  followUp.body = followUpBody(items, original.title.trim() || 'Untitled note', original.id);
  followUp.baseline_body = followUp.body;
  followUp.categories = [...request.categories];
  followUp.metadata.handoff = {
    continues: {
      original_id: original.id, created_on: request.today_date, copied_count: carriedItems.length, new_count: newItems.length,
    },
  };
  return followUp;
}

function finishTaskWithFollowUp(state, request) {
  const original = state.noteById(request.original_id);
  if (original.pin_locked) throw new Error('cannot create a follow-up from a PIN-locked task');
  const ulid = request.follow_up_ulid.trim().toLowerCase();
  if (!ULID_PATTERN.test(ulid)) throw new Error(`invalid follow-up ulid: ${request.follow_up_ulid}`);

  const carriedItems = singleLineItems(request.carried_items);
  const newItems = singleLineItems(request.new_items);

  let followUp = noteWithUlid(state, ulid);
  const reused = followUp !== null;
  if (reused) {
    if (!followUp.body.includes(buildNoteLinkUrl(original.id))) {
      throw new Error('the follow-up id already belongs to a note that is not a follow-up of this task');
    }
  } else if (request.links_saved_follow_up_only) {
    throw new Error('the saved follow-up is gone; nothing was changed');
  } else {
    followUp = newFollowUpNote(request, original, ulid, carriedItems, newItems);
    if (state.consumeInjectedFault(FOLLOW_UP_FAULTS.createFollowUp)) throw new Error('mock: the follow-up could not be saved');
    state.storeNote(followUp);
    state.createdNoteIds.push(followUp.id);
  }

  // core: a Done original that already has its record is skipped (a retry after it was closed); a
  // Cancelled one still moves to Done. A fixture follow-up without a record has none to copy.
  const records = original.metadata.handoff?.handed_off_to ?? [];
  const recordOwed = followUp.metadata.handoff?.continues?.original_id === original.id
    && !records.some((record) => record.follow_up_id === followUp.id);
  if (original.metadata.status !== 'done' || recordOwed) {
    const closed = applyWorkflowStatusChange(original.metadata, 'done', request.today_date);
    const record = recordOwed
      && handoffRecord(original, followUp, carriedItems, newItems, request.today_date, request.links_saved_follow_up_only);
    const metadata = record
      ? withTaskEvent(
        { ...closed, handoff: { ...closed.handoff, handed_off_to: [...records, record] } },
        { event: 'handed_off', on: request.today_date, follow_up_id: followUp.id },
      )
      : closed;
    if (state.consumeInjectedFault(FOLLOW_UP_FAULTS.closeOriginal)) {
      throw new Error('the follow-up was saved, but the task could not be marked done (mock fault); try again to finish it');
    }
    state.storeNote({ ...original, metadata });
  }
  return { original: state.noteById(original.id), follow_up: followUp, reused_existing_follow_up: reused };
}

/** core tasks::unfinished_follow_up: a saved follow-up its original does not record. */
function findUnfinishedFollowUp(state, originalId) {
  const recorded = state.noteById(originalId).metadata.handoff?.handed_off_to ?? [];
  const followUp = state.liveNotes().find((note) => note.metadata.handoff?.continues?.original_id === originalId
    && !recorded.some((record) => record.follow_up_id === note.id));
  if (!followUp) return null;
  const items = openChecklistItemTexts(followUp.body);
  const { copied_count } = followUp.metadata.handoff.continues;
  return {
    follow_up_id: followUp.id, title: followUp.title, categories: followUp.categories, pin_locked: false,
    carried_items: items.slice(0, copied_count), new_items: items.slice(copied_count),
  };
}

export function followUpHandlers(state) {
  return {
    find_unfinished_follow_up: ({ originalId }) => findUnfinishedFollowUp(state, originalId),
    finish_task_with_follow_up: ({ request }) => finishTaskWithFollowUp(state, request),
  };
}
