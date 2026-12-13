// The Notebox's "Sources / My notes" filter and the "everything from this source" filter a source
// badge sets. Client-side, on `metadata.origin.source`, mirroring core's SearchFilter::passes_provenance.

import { noteSourceOf } from '../../lib/noteSource';
import type { NoteDto } from '../../types';
import type { NoteboxFilters } from '../noteboxOptions';

export function noteMatchesNoteboxProvenance(
  note: Pick<NoteDto, 'metadata'>,
  filters: Pick<NoteboxFilters, 'provenance' | 'fromSource'>,
): boolean {
  const source = noteSourceOf(note);
  if (filters.provenance === 'sources' && !source) return false;
  if (filters.provenance === 'own_notes' && source) return false;
  if (filters.fromSource && source?.source_id !== filters.fromSource.sourceId) return false;
  return true;
}
