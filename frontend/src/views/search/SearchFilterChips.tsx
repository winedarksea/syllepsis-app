// One removable chip per active search filter, shown while the filter panel is closed. Each chip
// is a button whose accessible name says what it removes. In the other-books scope this book's
// filters are kept but not applied, so their chips show as paused rather than vanishing.

import { Icon } from '../../components/Icon';
import { NOTE_PROVENANCE_LABELS } from '../../lib/noteSource';
import {
  FRESHNESS_PRESETS, LENGTH_PRESETS, OTHER_BOOKS_SCOPE_CHIP_LABEL, SEARCH_VISIBILITY_LABELS, searchClassificationLabel,
  searchObjectTypeLabel, toggledListItem, type SearchFilterState,
} from './searchFilters';

const CHIP_REMOVE_ICON_SIZE_PX = 14;
export const SUSPENDED_FILTER_CHIP_TITLE = 'Paused: other books are searched by text only';

interface FilterChip {
  key: string;
  label: string;
  remove: () => void;
}

/** This book's filter chips; the other-books scope chip is added by the caller. */
function thisBookFilterChips(filters: SearchFilterState, onChange: (filters: SearchFilterState) => void): FilterChip[] {
  const update = (changes: Partial<SearchFilterState>) => () => onChange({ ...filters, ...changes });
  const chips: FilterChip[] = [];
  // Archived and Trash change which notes can match at all, so they lead.
  if (filters.visibility !== 'active') {
    chips.push({ key: 'visibility', label: SEARCH_VISIBILITY_LABELS[filters.visibility], remove: update({ visibility: 'active' }) });
  }
  if (filters.provenance !== 'any') {
    chips.push({ key: 'provenance', label: NOTE_PROVENANCE_LABELS[filters.provenance], remove: update({ provenance: 'any' }) });
  }
  filters.categories.forEach((category) => chips.push({
    key: `category:${category}`, label: `#${category}`, remove: update({ categories: toggledListItem(filters.categories, category) }),
  }));
  if (filters.freshnessIndex > 0) {
    chips.push({ key: 'freshness', label: FRESHNESS_PRESETS[filters.freshnessIndex].label, remove: update({ freshnessIndex: 0 }) });
  }
  if (filters.lengthIndex > 0) {
    chips.push({ key: 'length', label: LENGTH_PRESETS[filters.lengthIndex].label, remove: update({ lengthIndex: 0 }) });
  }
  filters.objectTypes.forEach((objectType) => chips.push({
    key: `type:${objectType}`, label: searchObjectTypeLabel(objectType), remove: update({ objectTypes: toggledListItem(filters.objectTypes, objectType) }),
  }));
  filters.classifications.forEach((classification) => chips.push({
    key: `classification:${classification}`,
    label: searchClassificationLabel(classification),
    remove: update({ classifications: toggledListItem(filters.classifications, classification) }),
  }));
  if (filters.starredOnly) chips.push({ key: 'starred', label: 'Starred only', remove: update({ starredOnly: false }) });
  return chips;
}

interface SearchFilterChipsProps {
  filters: SearchFilterState;
  onChange: (filters: SearchFilterState) => void;
}

export function SearchFilterChips({ filters, onChange }: SearchFilterChipsProps) {
  const thisBookChips = thisBookFilterChips(filters, onChange);
  const suspended = filters.allBooks;
  const scopeChip: FilterChip | null = filters.allBooks
    ? { key: 'other-books', label: OTHER_BOOKS_SCOPE_CHIP_LABEL, remove: () => onChange({ ...filters, allBooks: false }) }
    : null;
  if (!scopeChip && thisBookChips.length === 0) return null;
  return (
    <ul className="sv-active-chips" aria-label="Active filters">
      {scopeChip && <FilterChipItem chip={scopeChip} suspended={false} />}
      {thisBookChips.map((chip) => <FilterChipItem key={chip.key} chip={chip} suspended={suspended} />)}
    </ul>
  );
}

function FilterChipItem({ chip, suspended }: { chip: FilterChip; suspended: boolean }) {
  return (
    <li>
      <button
        type="button"
        className={`sv-chip${suspended ? ' sv-chip--suspended' : ''}`}
        aria-label={suspended ? `Remove paused filter: ${chip.label}` : `Remove filter: ${chip.label}`}
        title={suspended ? SUSPENDED_FILTER_CHIP_TITLE : undefined}
        onClick={chip.remove}
      >
        {chip.label}
        <Icon name="close" size={CHIP_REMOVE_ICON_SIZE_PX} />
      </button>
    </li>
  );
}
