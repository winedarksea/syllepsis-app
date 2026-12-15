// "Keep all as reference": the whole import stays outside the manuscript (core saves every note with
// `lifecycle.reference_only`), so it never joins the notes waiting to be placed. It is separate from
// "Import as source": that says who wrote the text, this says where it belongs. Off by default, for
// sources too, because it also marks the whole import as reviewed: the writer should choose that.

import type { TextImportCommitRequest } from '../../types';
import type { ImportDraft } from './importDraftStash';

type ReferenceChoice = Pick<ImportDraft, 'keepAsReference' | 'placementMode'>;

/** Core refuses a note that is both placed and reference-only. */
export function keepAsReferenceIsAvailable({ placementMode }: Pick<ImportDraft, 'placementMode'>): boolean {
  return placementMode === 'unsorted';
}

export function importKeepsNotesAsReference(choice: ReferenceChoice): boolean {
  return choice.keepAsReference && keepAsReferenceIsAvailable(choice);
}

/** Read from the draft for every attempt, so a retry of a part-way import sends it again. */
export function keepAsReferenceRequestField(choice: ReferenceChoice): Pick<TextImportCommitRequest, 'keep_as_reference'> {
  return importKeepsNotesAsReference(choice) ? { keep_as_reference: true } : {};
}

const OUTSIDE_MANUSCRIPT_EFFECT = 'You can still search, link and cite them, and they never wait to be placed.';

export const KEEP_AS_REFERENCE_OFFER =
  `Keeps the imported notes outside the manuscript. ${OUTSIDE_MANUSCRIPT_EFFECT}`;
export const KEEP_AS_REFERENCE_NEEDS_NO_PLACEMENT_REASON =
  'Not available with this placement, which puts the notes in the manuscript.';

/** What Import will do with the box ticked; `noteCount` is 0 until there is a preview. */
export function keptOutsideManuscriptPreview(noteCount: number): string {
  if (noteCount === 1) return '1 note will stay outside the manuscript. You can still search, link and cite it, and it never waits to be placed.';
  const notes = noteCount === 0 ? 'All imported notes' : `${noteCount} notes`;
  return `${notes} will stay outside the manuscript. ${OUTSIDE_MANUSCRIPT_EFFECT}`;
}
