// Carrying the user's edits across a re-prepared merge draft. A commit refused with a conflict
// (a participant changed after the preview) is retried against a fresh draft; the user's edited
// text must survive that, so only fields the user never touched take the fresh proposal.

import type { MergeDraft } from '../../types';

export interface MergeEditableFields {
  title: string;
  summary: string;
  body: string;
}

/** What changed between the draft the user edited and the fresh one. */
export interface MergeConflictNotice {
  /** Participants whose content hash changed, appeared or disappeared. */
  changedNoteIds: string[];
  /** The fresh proposed body, when it differs from the old one and the user's edited body was
   * kept instead; shown so the user can bring the new text into their edit. */
  newProposedBodyBesideEdit: string | null;
}

/** Core's `CoreError::Conflict` reaches the webview as "conflict: ..." (possibly wrapped). */
export function isMergeConflictError(message: string): boolean {
  return /\bconflict:/i.test(message);
}

export function editableFieldsOf(draft: MergeDraft): MergeEditableFields {
  return { title: draft.title, summary: draft.summary, body: draft.body };
}

export function hasEditsBeyondDraft(draft: MergeDraft, edited: MergeEditableFields): boolean {
  return edited.title !== draft.title || edited.summary !== draft.summary || edited.body !== draft.body;
}

function changedParticipantIds(previous: Record<string, string>, fresh: Record<string, string>): string[] {
  const allIds = new Set([...Object.keys(previous), ...Object.keys(fresh)]);
  return [...allIds].filter((noteId) => previous[noteId] !== fresh[noteId]);
}

/** Fields the user left as proposed adopt the fresh proposal; edited fields are kept verbatim. */
export function reconcileEditsWithFreshDraft(
  previousDraft: MergeDraft,
  freshDraft: MergeDraft,
  edited: MergeEditableFields,
): { fields: MergeEditableFields; notice: MergeConflictNotice } {
  const keepOrAdopt = (field: keyof MergeEditableFields) =>
    edited[field] === previousDraft[field] ? freshDraft[field] : edited[field];
  const fields = { title: keepOrAdopt('title'), summary: keepOrAdopt('summary'), body: keepOrAdopt('body') };
  const bodyEditKept = edited.body !== previousDraft.body;
  return {
    fields,
    notice: {
      changedNoteIds: changedParticipantIds(previousDraft.base_content_hashes, freshDraft.base_content_hashes),
      newProposedBodyBesideEdit: bodyEditKept && freshDraft.body !== previousDraft.body ? freshDraft.body : null,
    },
  };
}
