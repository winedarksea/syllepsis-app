// finish_task_with_follow_up, mirroring core app::tasks::follow_up: write the follow-up first,
// then close the original; a follow-up already holding the request's ulid (a retry) is reused,
// never duplicated. Scenarios arm failures with state.failNextWrite(FOLLOW_UP_FAULTS.*).
// The checklist and body rules are restated here rather than imported from src/lib: those modules
// import without file extensions, which the Node-run backend tests cannot resolve.
import { buildNoteLinkUrl, noteLinkMarkdown } from '../../../src/lib/noteLinks.ts';
import { FOLLOW_UP_FAULTS } from '../followUpFaults.js';
import { noteIdTitleSlug } from '../noteFactory.js';
import { newBlankNote } from './noteHandlers.js';
import { applyWorkflowStatusChange } from './taskHandlers.js';

// core CHECKLIST_ITEM_RE; no code masking (the fixture bodies have no checklist inside code).
const CHECKLIST_ITEM = /^[\s>]*(?:[-*+]|\d+[.)])\s+\[(.)\](?:\s|$)/;
const OPEN_MARKERS = new Set([' ', '/', '?', '>']);
// core FOLLOW_UP_LINK_BACK_PREFIX and the follow-up's checkbox.
const FOLLOW_UP_LINK_BACK_PREFIX = 'Follow-up to ';
const OPEN_CHECKLIST_ITEM_PREFIX = '- [ ] ';

const ULID_PATTERN = /^[0-9abcdefghjkmnpqrstvwxyz]{26}$/;

/** The note whose id ends in `ulid` (ids resolve on their ulid tail, whatever the slug). */
function noteWithUlid(state, ulid) {
  return state.liveNotes().find((note) => note.id.endsWith(`-${ulid}`)) ?? null;
}

function openChecklistItemTexts(body) {
  return body.split('\n').flatMap((line) => {
    const match = CHECKLIST_ITEM.exec(line);
    const text = match && OPEN_MARKERS.has(match[1]) ? line.slice(match[0].length).trim() : '';
    return text ? [text] : [];
  });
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

function newFollowUpNote(state, request, original, ulid) {
  const carriedItems = singleLineItems(request.carried_items);
  refuseItemsNoLongerOpen(original, carriedItems);
  const items = [...carriedItems, ...singleLineItems(request.new_items)];
  if (items.length === 0) throw new Error('choose at least one item for the follow-up');
  const title = request.follow_up_title.trim();
  const id = title ? `note-${noteIdTitleSlug(title)}-${ulid}` : `note-${ulid}`;
  const followUp = newBlankNote(id, 'note', title, 'todo');
  followUp.body = followUpBody(items, original.title.trim() || 'Untitled note', original.id);
  followUp.baseline_body = followUp.body;
  followUp.categories = [...request.categories];
  return followUp;
}

function finishTaskWithFollowUp(state, request) {
  const original = state.noteById(request.original_id);
  if (original.pin_locked) throw new Error('cannot create a follow-up from a PIN-locked task');
  const ulid = request.follow_up_ulid.trim().toLowerCase();
  if (!ULID_PATTERN.test(ulid)) throw new Error(`invalid follow-up ulid: ${request.follow_up_ulid}`);

  let followUp = noteWithUlid(state, ulid);
  const reused = followUp !== null;
  if (reused) {
    if (!followUp.body.includes(buildNoteLinkUrl(original.id))) {
      throw new Error('the follow-up id already belongs to a note that is not a follow-up of this task');
    }
  } else {
    followUp = newFollowUpNote(state, request, original, ulid);
    if (state.consumeInjectedFault(FOLLOW_UP_FAULTS.createFollowUp)) throw new Error('mock: the follow-up could not be saved');
    state.storeNote(followUp);
    state.createdNoteIds.push(followUp.id);
  }

  // core: only an already Done original is skipped; a Cancelled one still moves to Done.
  if (original.metadata.status !== 'done') {
    if (state.consumeInjectedFault(FOLLOW_UP_FAULTS.closeOriginal)) {
      throw new Error('the follow-up was saved, but the task could not be marked done (mock fault); try again to finish it');
    }
    state.storeNote({ ...original, metadata: applyWorkflowStatusChange(original.metadata, 'done', request.today_date) });
  }
  return { original: state.noteById(original.id), follow_up: followUp, reused_existing_follow_up: reused };
}

export function followUpHandlers(state) {
  return {
    finish_task_with_follow_up: ({ request }) => finishTaskWithFollowUp(state, request),
  };
}
