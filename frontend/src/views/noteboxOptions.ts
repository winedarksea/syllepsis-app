import type { ClassificationKind } from '../types';

/** 'unsorted' keeps the data name (`sorted` field); the UI calls it "Not in book". */
export type NoteboxScope = 'unsorted' | 'all' | 'uncategorized';
export type NoteboxClassification = ClassificationKind | 'all';

export const NOTEBOX_SCOPES: Record<NoteboxScope, string> = {
  unsorted: 'Not in book',
  all: 'All notes',
  uncategorized: 'Uncategorized',
};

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
