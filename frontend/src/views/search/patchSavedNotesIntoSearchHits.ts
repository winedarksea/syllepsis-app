// Notes the editor saved while a search session was held, applied to its hits on Back so an
// edited hit shows its new title at once. The snippet stays as held: only the search knows which
// passage matched, and the silent revalidation (the book changed) replaces it.

import { withoutHiddenMarkup } from '../../lib/hiddenMarkup';
import { stripMarkdownLine } from '../../lib/utils';
import type { NoteDto, SearchResults } from '../../types';

/** First plain-text body line, the frontend twin of the backend's SearchHit.first_line. */
function firstPlainTextLine(body: string): string {
  for (const line of withoutHiddenMarkup(body).split('\n')) {
    const stripped = stripMarkdownLine(line);
    if (stripped) return stripped;
  }
  return '';
}

export function patchSavedNotesIntoSearchResults(results: SearchResults | null, savedNotes: NoteDto[]): SearchResults | null {
  if (!results || savedNotes.length === 0) return results;
  const latestSavedById = new Map(savedNotes.map((note) => [note.id, note]));
  return {
    ...results,
    hits: results.hits.map((hit) => {
      const saved = latestSavedById.get(hit.note_id);
      if (!saved) return hit;
      return {
        ...hit,
        title: saved.title,
        // A PIN-locked copy carries placeholder text; never put it (or real body text) in place
        // of what search returned.
        summary: saved.pin_locked ? hit.summary : saved.summary,
        first_line: saved.pin_locked ? hit.first_line : firstPlainTextLine(saved.body),
        updated: saved.metadata.dates.updated,
      };
    }),
  };
}
