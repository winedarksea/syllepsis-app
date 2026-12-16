// One collected note or passage in the panel: its title, where it was collected from, an excerpt,
// and Open, Peek, Remove and the order controls.

import { useId } from 'react';
import { Icon } from '../components/Icon';
import { citableNoteSourceOf, sourceBadgeLabel } from '../lib/noteSource';
import { CollectedExcerpt } from './CollectedExcerpt';
import { COLLECTED_ORIGIN_LABELS } from './collectedNotesStore';
import type { LoadedCollectedNote } from './loadCollectedNotes';

const ROW_ICON_SIZE_PX = 16;

interface CollectedEntryRowProps {
  loaded: LoadedCollectedNote;
  onOpen: () => void;
  onPeek: () => void;
  onRemove: () => void;
  /** Null at the end it cannot move past. */
  onMoveUp: (() => void) | null;
  onMoveDown: (() => void) | null;
  /** While a draft is written from the list as it was: a change now would not reach it. */
  listLocked: boolean;
}

export function CollectedEntryRow({ loaded, onOpen, onPeek, onRemove, onMoveUp, onMoveDown, listLocked }: CollectedEntryRowProps) {
  const titleId = useId();
  const { title } = loaded;
  const source = citableNoteSourceOf(loaded.note);
  const linksToWholeNote = loaded.passageTarget?.kind === 'note';
  return (
    <li className={source ? 'collected-entry collected-entry--source' : 'collected-entry'} aria-labelledby={titleId}>
      <h3 className="collected-entry__title" id={titleId}>{title}</h3>
      <p className="collected-entry__origin">
        {source ? `Source: ${sourceBadgeLabel(source)}` : 'My note'} · {COLLECTED_ORIGIN_LABELS[loaded.entry.origin]}
        {linksToWholeNote && ' · Links to the whole note'}
      </p>
      <CollectedExcerpt loaded={loaded} />
      <div className="collected-entry__actions">
        <button type="button" className="btn btn--sm" aria-label={`Open “${title}”`} onClick={onOpen}>Open</button>
        <button type="button" className="btn btn--sm btn--ghost" aria-label={`Peek at “${title}”`} onClick={onPeek}>Peek</button>
        <button type="button" className="btn btn--sm btn--ghost" aria-label={`Remove “${title}” from the list`} disabled={listLocked} onClick={onRemove}>Remove</button>
        {(onMoveUp || onMoveDown) && (
          <span className="collected-entry__order">
            {/* aria-disabled, not disabled: focus stays on the button when a move reaches the end. */}
            <button
              type="button" className="btn btn--sm btn--ghost btn--icon" aria-label={`Move “${title}” up`} title="Move up"
              aria-disabled={onMoveUp === null} disabled={listLocked} onClick={() => onMoveUp?.()}
            >
              <Icon name="arrow_upward" size={ROW_ICON_SIZE_PX} />
            </button>
            <button
              type="button" className="btn btn--sm btn--ghost btn--icon" aria-label={`Move “${title}” down`} title="Move down"
              aria-disabled={onMoveDown === null} disabled={listLocked} onClick={() => onMoveDown?.()}
            >
              <Icon name="arrow_downward" size={ROW_ICON_SIZE_PX} />
            </button>
          </span>
        )}
      </div>
    </li>
  );
}
