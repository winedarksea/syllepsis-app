// Says, above the rows, that a source badge narrowed the Notebox to one source, and undoes it.
// Shown outside the Filters sheet because the writer did not open the sheet to get here.

import { Icon } from '../../components/Icon';
import type { NoteboxFilters } from '../noteboxOptions';
import './NoteboxSourceFilterChip.css';
import { filtersWithoutSourceListing } from './noteboxSourceFilterRequest';

const CHIP_ICON_SIZE_PX = 14;

interface NoteboxSourceFilterChipProps {
  filters: NoteboxFilters;
  onFiltersChange: (filters: NoteboxFilters) => void;
}

export function NoteboxSourceFilterChip({ filters, onFiltersChange }: NoteboxSourceFilterChipProps) {
  if (!filters.fromSource) return null;
  const { title } = filters.fromSource;
  return (
    <div className="notebox-source-filter">
      <div className="list-row-column notebox-source-filter__column">
        <button
          type="button"
          className="notebox-source-filter__chip"
          aria-label={`Remove filter: notes from ${title}`}
          onClick={() => onFiltersChange(filtersWithoutSourceListing(filters))}
        >
          <Icon name="format_quote" size={CHIP_ICON_SIZE_PX} />
          <span className="notebox-source-filter__label">From {title}</span>
          <Icon name="close" size={CHIP_ICON_SIZE_PX} />
        </button>
      </div>
    </div>
  );
}
