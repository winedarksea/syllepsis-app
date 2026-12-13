// The open book's name as a full-width button that switches books. The whole row is the target,
// so a long name gets the width a separate "Switch book" button used to take, and the accessible
// name says both what it does and which book is open.

import { Icon } from './Icon';

const BOOK_SWITCHER_ICON_SIZE = 18;

interface SidebarBookSwitcherProps {
  bookName: string;
  onSwitchBook: () => void;
  /** The editor is saving before the switch; a second press must wait. */
  switchingBook: boolean;
}

// The name stays put while saving: the visible "Saving…" and the disabled state carry the wait.
function sidebarBookSwitcherLabel(bookName: string): string {
  return `Switch book (open: ${bookName})`;
}

export function SidebarBookSwitcher({ bookName, onSwitchBook, switchingBook }: SidebarBookSwitcherProps) {
  const label = sidebarBookSwitcherLabel(bookName);
  return (
    <div className="sidebar-book">
      <button
        type="button"
        className="sidebar-book-switcher"
        onClick={onSwitchBook}
        disabled={switchingBook}
        aria-label={label}
        title={label}
      >
        <Icon name="menu_book" size={BOOK_SWITCHER_ICON_SIZE} className="sidebar-book-switcher-icon" />
        <span className="sidebar-book-name">{switchingBook ? 'Saving…' : bookName}</span>
        <Icon name="unfold_more" size={BOOK_SWITCHER_ICON_SIZE} className="sidebar-book-switcher-icon" />
      </button>
    </div>
  );
}
