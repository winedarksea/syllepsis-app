// Narrow shells only (CSS hides it above the sidebar breakpoint, where Search is always in the
// sidebar): a Search button in the page header, so finding a note never needs the drawer opened
// first. Not shown on Search itself.

import { APP_SHORTCUTS, labelWithShortcut } from '../lib/appShortcuts';
import { useStore } from '../lib/store';
import { Icon } from './Icon';

const PAGE_HEADER_SEARCH_ICON_SIZE = 22;
export const PAGE_HEADER_SEARCH_BUTTON_LABEL = 'Open search';

export function PageHeaderSearchButton() {
  const view = useStore((state) => state.view);
  const setView = useStore((state) => state.setView);
  if (view === 'search') return null;
  return (
    <button
      type="button"
      className="btn btn--ghost btn--icon page-header-search"
      onClick={() => setView('search')}
      aria-label={PAGE_HEADER_SEARCH_BUTTON_LABEL}
      title={labelWithShortcut('Search', APP_SHORTCUTS.openSearch.id)}
    >
      <Icon name="search" slot="search" size={PAGE_HEADER_SEARCH_ICON_SIZE} />
    </button>
  );
}
