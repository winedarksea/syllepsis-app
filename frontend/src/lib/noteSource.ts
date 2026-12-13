// How an imported source (metadata.origin.source) reads in the UI: the badge on rows and in the
// editor ("Chen et al. · PDF · p. 12"), the citation text a link to it carries, and the kinds the
// Import page offers. Core stores the kind as free text, so an unknown kind still gets a label.

import type { NoteDto, NoteProvenanceFilter, SourceOrigin } from '../types';

/** Kinds "Import as source" offers, with their labels; `pdf` and `text` match core's
 * SOURCE_KIND_PDF / SOURCE_KIND_TEXT. */
export const SOURCE_KIND_LABELS: Record<string, string> = {
  pdf: 'PDF',
  text: 'Text',
  article: 'Article',
  book: 'Book',
  web: 'Web page',
};

export const SOURCE_KIND_PDF = 'pdf';
export const SOURCE_KIND_TEXT = 'text';

/** Shown when a source's title was left blank in a hand-edited file. */
const UNTITLED_SOURCE_LABEL = 'Untitled source';
const BADGE_PART_SEPARATOR = ' · ';
/** En dash between the first and last page, as in printed citations. */
const PAGE_RANGE_DASH = '–';

/** The note's source, or null for the user's own writing. */
export function noteSourceOf(note: Pick<NoteDto, 'metadata'>): SourceOrigin | null {
  return note.metadata.origin?.source ?? null;
}

/**
 * The source to show on screen for a note: null while the note is PIN-locked and not unlocked.
 * Metadata reaches the UI even for locked notes, but the lock hides what a note contains, and
 * where its text came from is part of that (as Insert citation already treats it).
 */
export function shownNoteSourceOf(note: Pick<NoteDto, 'metadata' | 'pin_locked' | 'unlocked'>): SourceOrigin | null {
  if (note.pin_locked && !note.unlocked) return null;
  return noteSourceOf(note);
}

export function sourceKindLabel(kind: string | null | undefined): string | null {
  const trimmed = kind?.trim();
  if (!trimmed) return null;
  return SOURCE_KIND_LABELS[trimmed.toLowerCase()] ?? trimmed;
}

/** "p. 12", "pp. 12–13", or null when the importer did not know the pages. */
export function sourcePageLabel(source: { page_start?: number | null; page_end?: number | null }): string | null {
  const first = source.page_start ?? source.page_end ?? null;
  if (first === null) return null;
  const last = source.page_end ?? first;
  return last > first ? `pp. ${first}${PAGE_RANGE_DASH}${last}` : `p. ${first}`;
}

export function sourceTitleLabel(source: Pick<SourceOrigin, 'title'>): string {
  return source.title.trim() || UNTITLED_SOURCE_LABEL;
}

/** "Chen et al. · PDF · p. 12": title, kind and pages, each only when known. */
export function sourceBadgeLabel(source: SourceOrigin): string {
  return [sourceTitleLabel(source), sourceKindLabel(source.kind), sourcePageLabel(source)]
    .filter((part): part is string => Boolean(part))
    .join(BADGE_PART_SEPARATOR);
}

/** The visible text of a citation link: "Chen et al., p. 12". */
export function sourceCitationText(source: SourceOrigin): string {
  const pages = sourcePageLabel(source);
  return pages ? `${sourceTitleLabel(source)}, ${pages}` : sourceTitleLabel(source);
}

/** The "Sources / My notes" choice, shared by the Notebox and Search filters. */
export const NOTE_PROVENANCE_LABELS: Record<NoteProvenanceFilter, string> = {
  any: 'All notes',
  sources: 'Sources',
  own_notes: 'My notes',
};

export const NOTE_PROVENANCE_CHOICES: NoteProvenanceFilter[] = ['any', 'sources', 'own_notes'];

/** The Commentary panel's title on a source note: what the writer adds there is their own
 * annotation, kept apart from the source's text. */
export const SOURCE_COMMENTARY_PANEL_TITLE = 'My notes on this source';
const COMMENTARY_PANEL_TITLE = 'Commentary';

export function commentaryPanelTitle(note: Pick<NoteDto, 'metadata' | 'pin_locked' | 'unlocked'>): string {
  return shownNoteSourceOf(note) ? SOURCE_COMMENTARY_PANEL_TITLE : COMMENTARY_PANEL_TITLE;
}
