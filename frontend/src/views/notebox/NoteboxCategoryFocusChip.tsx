// The chip under the Notebox header while it lists only notes tagged with one category (opened
// from Book View ▸ Arrange). Clearing it shows the whole scope again.

import { Icon } from '../../components/Icon';
import { clearNoteboxCategoryFocus } from './noteboxCategoryFocus';

const CLEAR_ICON_SIZE = 16;

export function NoteboxCategoryFocusChip({ category }: { category: string }) {
  return (
    <div className="notebox-category-focus list-row-column">
      <span className="notebox-category-focus__label">Only notes tagged <strong>#{category}</strong></span>
      <button
        type="button"
        className="btn btn--ghost btn--sm"
        onClick={clearNoteboxCategoryFocus}
        aria-label={`Show all notes, not only #${category}`}
      >
        <Icon name="close" size={CLEAR_ICON_SIZE} />
        Show all
      </button>
    </div>
  );
}
