// The Filters control in a header's action row: a sliders icon that opens a filter sheet, with a
// badge counting the filter groups changed from their defaults, so saved filters stay visible.
// The accessible name carries the count too ("Filters (2)").

import { Icon } from './Icon';
import './FiltersButton.css';

const FILTERS_BUTTON_ICON_SIZE = 20;

interface FiltersButtonProps {
  /** Filter groups changed from their defaults; 0 hides the badge. */
  activeCount: number;
  /** The sheet is open. */
  expanded: boolean;
  /** Id of the open sheet, for aria-controls. */
  controlsId?: string;
  onOpen: () => void;
  className?: string;
}

function filtersButtonLabel(activeCount: number): string {
  return activeCount === 0 ? 'Filters' : `Filters (${activeCount})`;
}

export function FiltersButton({ activeCount, expanded, controlsId, onOpen, className }: FiltersButtonProps) {
  const label = filtersButtonLabel(activeCount);
  return (
    <button
      type="button"
      className={['btn btn--ghost btn--icon filters-button', activeCount > 0 ? 'filters-button--active' : '', className]
        .filter(Boolean).join(' ')}
      aria-label={label}
      title={label}
      aria-haspopup="dialog"
      aria-expanded={expanded}
      aria-controls={expanded ? controlsId : undefined}
      onClick={(event) => {
        // Safari and Android WebView do not focus a clicked button; the sheet returns focus here.
        event.currentTarget.focus({ preventScroll: true });
        onOpen();
      }}
    >
      <Icon name="tune" size={FILTERS_BUTTON_ICON_SIZE} />
      {activeCount > 0 && <span className="filters-button__badge" aria-hidden="true">{activeCount}</span>}
    </button>
  );
}
