import type { ClassificationKind } from '../types';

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

/** Filters the options dialog sets; scope and sort live in the header. */
export interface NoteboxFilters {
  classification: NoteboxClassification;
  includeArchived: boolean;
  includePrivate: boolean;
}

export const DEFAULT_NOTEBOX_FILTERS: NoteboxFilters = {
  classification: 'all',
  includeArchived: false,
  includePrivate: false,
};

export function activeNoteboxFilterCount(filters: NoteboxFilters): number {
  return Number(filters.classification !== DEFAULT_NOTEBOX_FILTERS.classification)
    + Number(filters.includeArchived !== DEFAULT_NOTEBOX_FILTERS.includeArchived)
    + Number(filters.includePrivate !== DEFAULT_NOTEBOX_FILTERS.includePrivate);
}
