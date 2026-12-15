// Collect, or take back off the list: an icon beside a row or passage, a labelled button where
// there is room. Pressed means collected.

import type { KeyboardEvent } from 'react';
import { Icon } from '../components/Icon';
import { useIsCollected, type CollectRequest } from './collectedNotesStore';
import { toggleCollected } from './collectNote';
import './CollectedNotes.css';

const COLLECT_ICON_SIZE_PX = 16;

interface CollectToggleProps {
  request: CollectRequest;
  /** What is collected, for the button's name ("Collect “Trial 17”"). */
  subject: string;
  /** Show "Collect" / "Collected" beside the icon. */
  labelled?: boolean;
  className?: string;
  /** For rows of a roving-focus list. */
  tabIndex?: number;
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void;
  onFocus?: () => void;
}

export function CollectToggle({ request, subject, labelled = false, className, tabIndex, onKeyDown, onFocus }: CollectToggleProps) {
  const collected = useIsCollected(request.noteId, request.passage);
  return (
    <button
      type="button"
      className={['btn btn--ghost btn--sm collect-toggle', !labelled && 'btn--icon', className].filter(Boolean).join(' ')}
      aria-pressed={collected}
      // The name stays the same in both states; aria-pressed says which.
      aria-label={`Collect “${subject}”`}
      title={collected ? 'Collected. Press to remove it from the list.' : 'Collect to compare'}
      tabIndex={tabIndex}
      onKeyDown={onKeyDown}
      onFocus={onFocus}
      onClick={() => toggleCollected(request)}
    >
      <Icon name={collected ? 'library_add_check' : 'library_add'} size={COLLECT_ICON_SIZE_PX} />
      {labelled && (collected ? 'Collected' : 'Collect')}
    </button>
  );
}
