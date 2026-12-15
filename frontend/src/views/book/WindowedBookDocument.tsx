// Mounts only the Book View blocks the windowing hook reports as near the viewport, each placed
// at its measured offset inside a spacer the height of the whole book.

import type { RefObject } from 'react';
import { BookBlockView } from './BookBlockView';
import type { BookBlock } from './bookBlocks';
import type { BookVirtualizer } from './useBookWindowing';
import { useProseClickGate } from './useProseClickGate';
import type { NoteScreenMode } from '../../types';

export function WindowedBookDocument({ blocks, virtualizer, documentRef, onOpenNote, onOpenCategory }: {
  blocks: BookBlock[];
  virtualizer: BookVirtualizer;
  documentRef: RefObject<HTMLDivElement | null>;
  onOpenNote: (id: string, mode?: NoteScreenMode) => void;
  onOpenCategory: (category: string) => void;
}) {
  const scrollMargin = virtualizer.options.scrollMargin;
  const { onPointerDownCapture, openOnPlainClick } = useProseClickGate(documentRef);
  return (
    <div
      ref={documentRef}
      className="bv-document bv-document--windowed"
      style={{ height: virtualizer.getTotalSize() }}
      onPointerDownCapture={onPointerDownCapture}
    >
      {virtualizer.getVirtualItems().map((virtualItem) => (
        <div
          key={virtualItem.key}
          data-index={virtualItem.index}
          ref={virtualizer.measureElement}
          className="bv-block"
          style={{ transform: `translateY(${virtualItem.start - scrollMargin}px)` }}
        >
          <BookBlockView
            block={blocks[virtualItem.index]}
            onOpenNote={onOpenNote}
            onOpenCategory={onOpenCategory}
            openOnPlainClick={openOnPlainClick}
          />
        </div>
      ))}
    </div>
  );
}
