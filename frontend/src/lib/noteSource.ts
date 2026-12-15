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

/** " · PDF · p. 12": what follows the title in the badge, kind and pages only when known. */
export function sourceBadgeLabelAfterTitle(source: SourceOrigin): string {
  return [sourceKindLabel(source.kind), sourcePageLabel(source)]
    .filter((part): part is string => Boolean(part))
    .map((part) => `${BADGE_PART_SEPARATOR}${part}`)
    .join('');
}

/** "Chen et al. · PDF · p. 12". */
export function sourceBadgeLabel(source: SourceOrigin): string {
  return `${sourceTitleLabel(source)}${sourceBadgeLabelAfterTitle(source)}`;
}

/** A "#word" after a space, which core reads as an inline category tag even inside link text. */
const INLINE_TAG_MARK_IN_TITLE = /(\s)#(?=[A-Za-z0-9])/g;

/** The visible text of a citation link: "Chen et al., p. 12". A title's "Report #5" is written
 * "Report 5": citing a source must not file the citing note under a new category. */
export function sourceCitationText(source: SourceOrigin): string {
  const title = sourceTitleLabel(source).replace(INLINE_TAG_MARK_IN_TITLE, '$1');
  const pages = sourcePageLabel(source);
  return pages ? `${title}, ${pages}` : title;
}

/** Whether a citation may name this note's source: not for a PIN-locked note, even unlocked, since
 * the citing note's text is plain on disk (see lib/noteLinkText.ts). */
export function citableNoteSourceOf(note: Pick<NoteDto, 'metadata' | 'pin_locked'>): SourceOrigin | null {
  return note.pin_locked ? null : noteSourceOf(note);
}

/** The "Sources / My notes" choice, shared by the Notebox and Search filters. */
export const NOTE_PROVENANCE_LABELS: Record<NoteProvenanceFilter, string> = {
  any: 'All notes',
  sources: 'Sources',
  own_notes: 'My notes',
};

export const NOTE_PROVENANCE_CHOICES: NoteProvenanceFilter[] = ['any', 'sources', 'own_notes'];
