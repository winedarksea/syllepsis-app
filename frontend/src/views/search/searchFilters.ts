// The Search view's filter model: one plain object (so a session can be held and compared as a
// whole), the presets behind its selects, and its translation into the backend SearchFilter.

import type { ClassificationKind, NoteProvenanceFilter, NoteVisibility, ObjectType, SearchFilter } from '../../types';
import { humanize } from '../../lib/utils';
import { NOTEBOX_CLASSIFICATIONS } from '../noteboxOptions';

export const ALL_SEARCH_OBJECT_TYPES: ObjectType[] = ['note', 'table', 'picture', 'drawing'];

export const ALL_SEARCH_CLASSIFICATIONS: ClassificationKind[] = [
  'note', 'qa', 'reference', 'quote', 'code', 'todo', 'idea',
  'hypothesis', 'factual_claim', 'rule_or_requirement', 'principle', 'preference',
  'procedure', 'context', 'analysis_or_interpretation', 'narrative',
];

const MILLISECONDS_PER_DAY = 24 * 3600 * 1000;

export const FRESHNESS_PRESETS: { label: string; days: number | null }[] = [
  { label: 'Any time', days: null },
  { label: 'Today', days: 1 },
  { label: '7 days', days: 7 },
  { label: '30 days', days: 30 },
  { label: 'This year', days: 365 },
];

export const LENGTH_PRESETS: { label: string; min: number | null; max: number | null }[] = [
  { label: 'Any length', min: null, max: null },
  { label: 'Short (< 200)', min: null, max: 200 },
  { label: 'Medium (200–1000)', min: 200, max: 1000 },
  { label: 'Long (> 1000)', min: 1000, max: null },
];

export const SEARCH_VISIBILITY_LABELS: Record<NoteVisibility, string> = {
  active: 'Active',
  archived: 'Archived',
  trash: 'Trash',
  hidden: 'Private',
};

/** The visibilities the panel offers (private notes are not searched from here). */
export const SEARCH_VISIBILITY_OPTIONS: NoteVisibility[] = ['active', 'archived', 'trash'];

/** The other-books scope searches every tracked book except the open one, matching words in titles
 * and text only; none of this book's filters apply there. */
export const OTHER_BOOKS_SCOPE_LABEL = 'Search other books';
export const OTHER_BOOKS_SCOPE_CHIP_LABEL = 'Other books';
export const OTHER_BOOKS_SCOPE_NOTE =
  'Matches words in titles and text of your other books. The filters for this book are paused.';

export interface SearchFilterState {
  /** The other-books scope (see OTHER_BOOKS_SCOPE_LABEL); the name predates it skipping this book. */
  allBooks: boolean;
  categories: string[];
  /** Index into FRESHNESS_PRESETS; 0 is "Any time". */
  freshnessIndex: number;
  /** Index into LENGTH_PRESETS; 0 is "Any length". */
  lengthIndex: number;
  objectTypes: ObjectType[];
  classifications: ClassificationKind[];
  starredOnly: boolean;
  visibility: NoteVisibility;
  /** Sources versus the writer's own notes (core's SearchFilter.provenance). */
  provenance: NoteProvenanceFilter;
}

export const DEFAULT_SEARCH_FILTERS: SearchFilterState = {
  allBooks: false,
  categories: [],
  freshnessIndex: 0,
  lengthIndex: 0,
  objectTypes: [],
  classifications: [],
  starredOnly: false,
  visibility: 'active',
  provenance: 'any',
};

/** Search started from a category page: only the category filter, so nothing left from an earlier
 * session narrows it unseen. */
export function searchFiltersForCategories(categoryNames: string[]): SearchFilterState {
  return { ...DEFAULT_SEARCH_FILTERS, categories: categoryNames };
}

/** Filters that narrow the results shown. In the other-books scope only the scope itself does:
 * the rest are kept for the return to this book but are not applied. */
export function activeSearchFilterCount(filters: SearchFilterState): number {
  if (filters.allBooks) return 1;
  return [
    filters.categories.length > 0,
    filters.freshnessIndex > 0,
    filters.lengthIndex > 0,
    filters.objectTypes.length > 0,
    filters.classifications.length > 0,
    filters.starredOnly,
    filters.allBooks,
    filters.visibility !== 'active',
    filters.provenance !== 'any',
  ].filter(Boolean).length;
}

export function buildBackendSearchFilter(filters: SearchFilterState): SearchFilter {
  const freshnessPreset = FRESHNESS_PRESETS[filters.freshnessIndex];
  const lengthPreset = LENGTH_PRESETS[filters.lengthIndex];
  return {
    visibility: filters.visibility,
    categories: filters.categories,
    updated_after: freshnessPreset.days
      ? new Date(Date.now() - freshnessPreset.days * MILLISECONDS_PER_DAY).toISOString()
      : null,
    min_body_len: lengthPreset.min,
    max_body_len: lengthPreset.max,
    object_types: filters.objectTypes,
    classifications: filters.classifications,
    starred_only: filters.starredOnly,
    provenance: filters.provenance,
    // "Everything from one source" is listed in the Notebox, so Search never narrows to one id.
    source_id: null,
  };
}

/** Identifies one search: results answer exactly one key, and a held session is reused only for
 * the key its results answer. */
export function searchRequestKey(query: string, filters: SearchFilterState): string {
  return JSON.stringify([query, filters]);
}

/** The query a `searchRequestKey` was made from. */
export function searchRequestKeyQuery(requestKey: string): string {
  const [query] = JSON.parse(requestKey) as [string, SearchFilterState];
  return query;
}

export function toggledListItem<Item>(items: Item[], item: Item): Item[] {
  return items.includes(item) ? items.filter((existing) => existing !== item) : [...items, item];
}

export function searchObjectTypeLabel(objectType: ObjectType): string {
  return humanize(objectType);
}

export function searchClassificationLabel(classification: ClassificationKind): string {
  return NOTEBOX_CLASSIFICATIONS[classification];
}
