import type { ClassificationKind, NoteDto, TimelineDateField } from '../types';

export type NoteboxScope = 'unsorted' | 'all' | 'uncategorized';
export type NoteboxClassification = ClassificationKind | 'all';
export type NoteboxSortDirection = 'desc' | 'asc';

export const NOTEBOX_SCOPES: Record<NoteboxScope, string> = {
  unsorted: 'Unsorted',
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

export const NOTEBOX_SORT_FIELDS: Record<TimelineDateField, string> = {
  created: 'Created',
  updated: 'Updated',
  scheduled: 'Scheduled',
  started: 'Started',
  due: 'Due',
  completed: 'Completed',
};

export const NOTEBOX_SORT_DIRECTIONS: Record<NoteboxSortDirection, string> = {
  desc: 'Latest first',
  asc: 'Earliest first',
};

export function noteDateValue(note: NoteDto, field: TimelineDateField): string | undefined {
  const dates = note.metadata.dates;
  return field === 'created' || field === 'updated' ? dates[field] : dates[field]?.date;
}
