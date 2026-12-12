// One removable chip per active search filter, shown while the filter panel is closed. Each chip
// is a button whose accessible name says what it removes.

import { Icon } from '../../components/Icon';
import {
  FRESHNESS_PRESETS, LENGTH_PRESETS, SEARCH_VISIBILITY_LABELS, searchClassificationLabel,
  searchObjectTypeLabel, toggledListItem, type SearchFilterState,
} from './searchFilters';

const CHIP_REMOVE_ICON_SIZE_PX = 14;

interface FilterChip {
  key: string;
  label: string;
  remove: () => void;
}

function activeFilterChips(filters: SearchFilterState, onChange: (filters: SearchFilterState) => void): FilterChip[] {
  const update = (changes: Partial<SearchFilterState>) => () => onChange({ ...filters, ...changes });
  const chips: FilterChip[] = [];
  // Archived and Trash change which notes can match at all, so they lead.
  if (filters.visibility !== 'active') {
    chips.push({ key: 'visibility', label: SEARCH_VISIBILITY_LABELS[filters.visibility], remove: update({ visibility: 'active' }) });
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
  if (filters.allBooks) chips.push({ key: 'all-books', label: 'All books', remove: update({ allBooks: false }) });
  return chips;
}

interface SearchFilterChipsProps {
  filters: SearchFilterState;
  onChange: (filters: SearchFilterState) => void;
}

export function SearchFilterChips({ filters, onChange }: SearchFilterChipsProps) {
  const chips = activeFilterChips(filters, onChange);
  if (chips.length === 0) return null;
  return (
    <ul className="sv-active-chips" aria-label="Active filters">
      {chips.map((chip) => (
        <li key={chip.key}>
          <button type="button" className="sv-chip" aria-label={`Remove filter: ${chip.label}`} onClick={chip.remove}>
            {chip.label}
            <Icon name="close" size={CHIP_REMOVE_ICON_SIZE_PX} />
          </button>
        </li>
      ))}
    </ul>
  );
}
