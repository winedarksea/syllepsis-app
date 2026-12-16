import type { ClassificationKind, NoteProvenanceFilter } from '../types';

/** Recent: every active note, wherever it stands. To place: notes waiting for a place in the book
 * (not placed, not kept as reference; the sidebar badge counts these). Uncategorized: no category.
 * This import: one import batch's notes still to review (To place, narrowed to the batch). */
export type NoteboxScope = 'recent' | 'to_place' | 'uncategorized' | 'this_import';
export type NoteboxClassification = ClassificationKind | 'all';

export const NOTEBOX_SCOPES: Record<NoteboxScope, string> = {
  recent: 'Recent',
  to_place: 'To place',
  uncategorized: 'Uncategorized',
  this_import: 'This import',
};

/** Scopes that list only notes waiting for a place, so a placed note leaves the list and every
 * eligible row offers direct placement. */
export function noteboxScopeListsNotesAwaitingPlacement(scope: NoteboxScope): boolean {
  return scope === 'to_place' || scope === 'this_import';
}

/** Where a book with no remembered scope starts. */
export const DEFAULT_NOTEBOX_SCOPE: NoteboxScope = 'recent';

export function isNoteboxScope(value: unknown): value is NoteboxScope {
  return typeof value === 'string' && Object.hasOwn(NOTEBOX_SCOPES, value);
}

export const NOTEBOX_CLASSIFICATIONS: Record<NoteboxClassification, string> = {
  all: 'All classifications',
  note: 'Note',
  qa: 'Q&A',
  reference: 'Reference',
  quote: 'Quote',
  code: 'Code',
  todo: 'Todo',
  idea: 'Idea',
  hypothesis: 'Hypothesis',
  factual_claim: 'Factual claim',
  rule_or_requirement: 'Rule or requirement',
  principle: 'Principle',
  preference: 'Preference',
  procedure: 'Procedure',
  context: 'Context',
  analysis_or_interpretation: 'Analysis or interpretation',
  narrative: 'Narrative',
};

/** One imported source, as the Notebox lists "everything from this source" (a source badge). */
export interface NoteboxSourceFilter {
  sourceId: string;
  /** For the chip; the id alone decides which notes pass. */
  title: string;
  /** The writer's archived setting before the badge turned it on, restored when the filter goes. */
  includeArchivedBeforeListing: boolean;
}

/** Filters the options dialog sets; scope and sort live in the header. */
export interface NoteboxFilters {
  classification: NoteboxClassification;
  includeArchived: boolean;
  includePrivate: boolean;
  /** Sources versus the writer's own notes. */
  provenance: NoteProvenanceFilter;
  /** Only notes from this one source; set by a source badge. */
  fromSource: NoteboxSourceFilter | null;
  /** Only notes with no incoming link and no category (the Orphan rule, counted by core). */
  orphansOnly: boolean;
  /** Only notes opened often on this device (core's Evergreen rule). */
  oftenOpenedOnly: boolean;
}

export const DEFAULT_NOTEBOX_FILTERS: NoteboxFilters = {
  classification: 'all',
  includeArchived: false,
  includePrivate: false,
  provenance: 'any',
  fromSource: null,
  orphansOnly: false,
  oftenOpenedOnly: false,
};

export function activeNoteboxFilterCount(filters: NoteboxFilters): number {
  return Number(filters.classification !== DEFAULT_NOTEBOX_FILTERS.classification)
    + Number(filters.includeArchived !== DEFAULT_NOTEBOX_FILTERS.includeArchived)
    + Number(filters.includePrivate !== DEFAULT_NOTEBOX_FILTERS.includePrivate)
    + Number(filters.provenance !== DEFAULT_NOTEBOX_FILTERS.provenance)
    + Number(filters.fromSource !== null)
    + Number(filters.orphansOnly !== DEFAULT_NOTEBOX_FILTERS.orphansOnly)
    + Number(filters.oftenOpenedOnly !== DEFAULT_NOTEBOX_FILTERS.oftenOpenedOnly);
}
