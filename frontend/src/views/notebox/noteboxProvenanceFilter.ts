// The Notebox's "Sources / My notes" filter and the "everything from this source" filter a source
// badge sets. Client-side, on `metadata.origin.source`, mirroring core's SearchFilter::passes_provenance.

import { noteSourceOf } from '../../lib/noteSource';
import type { NoteDto } from '../../types';
import type { NoteboxFilters } from '../noteboxOptions';

/**
 * A locked note's provenance is hidden with its text, so any provenance filter leaves it out of
 * both lists rather than sorting it (core's search leaves locked notes out the same way).
 */
export function noteMatchesNoteboxProvenance(
  note: Pick<NoteDto, 'metadata' | 'pin_locked' | 'unlocked'>,
  filters: Pick<NoteboxFilters, 'provenance' | 'fromSource'>,
): boolean {
  const filtersOnProvenance = filters.provenance !== 'any' || filters.fromSource !== null;
  if (filtersOnProvenance && note.pin_locked && !note.unlocked) return false;
  const source = noteSourceOf(note);
  if (filters.provenance === 'sources' && !source) return false;
  if (filters.provenance === 'own_notes' && source) return false;
  if (filters.fromSource && source?.source_id !== filters.fromSource.sourceId) return false;
  return true;
}
