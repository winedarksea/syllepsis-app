// Note backlinks and queued AI jobs, for the editor rail. `note_backlinks` mirrors core's: every
// live note whose body links to (or mentions) the asked-for note, merges followed, title-sorted,
// with a plain excerpt of the line holding the first link. Code spans are not excluded: fixture
// bodies hold no links inside code.
import { parseNoteLinkUrl } from '../../../src/lib/noteLinks.ts';

// Matches core's excerpt cut closely enough for a rail row.
const BACKLINK_EXCERPT_MAX_CHARS = 160;
const MARKDOWN_LINK_MARKUP = /\[([^\]]*)\]\([^)]*\)/g;
const MARKDOWN_LINK_DESTINATION = /\]\(<?([^\s()<>]+)>?\)/g;
/** Core's REFERENCE_RE: `@` after whitespace or at the start. */
const LEGACY_MENTION = /(?:^|\s)@([A-Za-z0-9][\w-]*)/g;
const UNTITLED_LINK_LABEL = 'Untitled note';

/** Every note reference a body holds: link destinations, then legacy mention tokens. */
function noteReferencesIn(body) {
  const linkRefs = Array.from(body.matchAll(MARKDOWN_LINK_DESTINATION), (match) => parseNoteLinkUrl(match[1])?.noteRef).filter(Boolean);
  const mentionRefs = Array.from(body.replace(MARKDOWN_LINK_MARKUP, ' ').matchAll(LEGACY_MENTION), (match) => match[1]);
  return [...linkRefs, ...mentionRefs];
}

function noteLinkLabel(note) {
  return note.title || note.body.split('\n').find((line) => line.trim())?.replace(MARKDOWN_LINK_MARKUP, '$1').trim() || UNTITLED_LINK_LABEL;
}

function backlinkExcerpt(body, linkedNoteRef) {
  const line = body.split('\n').find((candidate) => candidate.includes(linkedNoteRef)) ?? '';
  return line.replace(MARKDOWN_LINK_MARKUP, '$1').trim().slice(0, BACKLINK_EXCERPT_MAX_CHARS);
}

function noteBacklinks(state, targetNoteId) {
  return state.liveNotes()
    .filter((note) => note.id !== targetNoteId)
    .flatMap((note) => {
      const linkedRef = noteReferencesIn(note.body).find((noteRef) => state.resolveNoteLink(noteRef) === targetNoteId);
      return linkedRef ? [{ note_id: note.id, title: noteLinkLabel(note), excerpt: backlinkExcerpt(note.body, linkedRef) }] : [];
    })
    .sort((left, right) => left.title.localeCompare(right.title));
}

export function linkAndJobHandlers(state) {
  let nextJobNumber = 1;
  return {
    note_backlinks: ({ id }) => noteBacklinks(state, id),
    enqueue_llm_job: ({ request }) => ({
      job_id: `mock-job-${nextJobNumber++}`, status: 'queued', target_note_id: request.target_note_id, task: request.task,
      proposal: null, commentary_id: null, auto_applied: false, error: null,
    }),
  };
}
