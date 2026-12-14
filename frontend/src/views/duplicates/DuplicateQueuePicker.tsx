// The narrow-width queue control: Previous, a "4 of 20" button that opens a sheet listing every
// pair, and Next. It replaces the side list, which on a phone pushed the selected pair off screen.

import { useState } from 'react';
import { Dialog } from '../../components/Dialog';
import type { DuplicateReviewPair } from '../../types';
import { pairKey, pairTitle, queuePositionLabel, queueStepAccessibleName } from './duplicateReviewQueue';

export const QUEUE_SHEET_TITLE = 'Pairs to review';

/** One queue row: the pair's titles and its score. Shared by the wide side list and the sheet. */
export function DuplicateQueueRow({ pair, selected, onSelect }: {
  pair: DuplicateReviewPair;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      className={`dr-list-item${selected ? ' dr-list-item-selected' : ''}`}
      aria-current={selected ? 'true' : undefined}
      onClick={onSelect}
    >
      <span className="dr-list-title">{pairTitle(pair)}</span>
      <span className="dr-list-score">{Math.round(pair.score * 100)}%</span>
    </button>
  );
}

function scrollRowIntoView(row: HTMLLIElement | null) {
  row?.scrollIntoView?.({ block: 'nearest' });
}

export function DuplicateQueuePicker({ queue, selectedIndex, onSelectIndex }: {
  queue: DuplicateReviewPair[];
  selectedIndex: number;
  onSelectIndex: (index: number) => void;
}) {
  const [sheetOpen, setSheetOpen] = useState(false);
  const positionLabel = queuePositionLabel(selectedIndex, queue.length);
  return (
    <div className="dr-queue-picker">
      <button
        type="button"
        className="btn"
        aria-label={queueStepAccessibleName('Previous', selectedIndex - 1, queue)}
        disabled={selectedIndex === 0}
        onClick={() => onSelectIndex(selectedIndex - 1)}
      >
        Previous
      </button>
      <button
        type="button"
        className="btn dr-queue-position"
        aria-haspopup="dialog"
        aria-label={`Pair ${positionLabel}, show all pairs`}
        onClick={() => setSheetOpen(true)}
      >
        {positionLabel}
      </button>
      <button
        type="button"
        className="btn"
        aria-label={queueStepAccessibleName('Next', selectedIndex + 1, queue)}
        disabled={selectedIndex >= queue.length - 1}
        onClick={() => onSelectIndex(selectedIndex + 1)}
      >
        Next
      </button>
      <Dialog
        open={sheetOpen}
        onClose={() => setSheetOpen(false)}
        title={QUEUE_SHEET_TITLE}
        sheet
        actions={<button type="button" className="btn" onClick={() => setSheetOpen(false)}>Close</button>}
      >
        <ol className="dr-list dr-queue-sheet-list">
          {queue.map((pair, index) => (
            // The selected row starts in view, however far down a long queue it is.
            <li key={pairKey(pair)} ref={index === selectedIndex ? scrollRowIntoView : undefined}>
              <DuplicateQueueRow
                pair={pair}
                selected={index === selectedIndex}
                onSelect={() => { onSelectIndex(index); setSheetOpen(false); }}
              />
            </li>
          ))}
        </ol>
      </Dialog>
    </div>
  );
}
