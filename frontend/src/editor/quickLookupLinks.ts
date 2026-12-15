// The link the lookup inserts for a chosen option.

import { noteLinkText, type NoteLabelParts } from '../lib/noteLinkText';
import { sectionLinkText, type PassageLinkTarget } from '../lib/passageLinks';
import type { SearchHit } from '../types';
import type { NoteLinkToInsert } from './noteLinkInsertion';

export function searchHitLabelParts(hit: SearchHit): NoteLabelParts {
  return { title: hit.title, firstLine: hit.first_line, summary: hit.summary };
}

/** `passageTarget` null: the note itself was chosen. `pinLocked`: what reading the note said. The
 * search index never holds a PIN-locked note, so without a read only a passage check that found
 * the note locked since the search calls for the neutral label. */
export function linkToHit(hit: SearchHit, passageTarget: PassageLinkTarget | null, pinLocked = false): NoteLinkToInsert {
  const noteId = hit.note_id;
  const foundLocked = passageTarget?.kind === 'note' && passageTarget.reason === 'pin-locked';
  const noteLabel = noteLinkText({ ...searchHitLabelParts(hit), pinLocked: pinLocked || foundLocked });
  return passageTarget?.kind === 'section'
    ? { linkText: sectionLinkText(noteLabel, passageTarget.heading), noteId, headingSlug: passageTarget.headingSlug }
    : { linkText: noteLabel, noteId };
}
