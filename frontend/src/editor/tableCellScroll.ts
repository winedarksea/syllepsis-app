// Brings a focused cell fully into view inside the grid's scroll box, both axes, clear of the
// sticky header row and the pinned first column, which would otherwise sit on top of it. The
// sticky sizes become the box's scroll-padding, so the browser's own focus and keyboard-resize
// scrolling (which can run after the focus event) also stops short of the sticky cells.

interface StickyEdges { headerRow: HTMLElement | null; pinnedColumnCell: HTMLElement | null }

export function scrollCellClearOfStickyEdges(
  scrollBox: HTMLElement, cell: HTMLElement, { headerRow, pinnedColumnCell }: StickyEdges,
) {
  const cellIsSticky = !!headerRow?.contains(cell) || !!pinnedColumnCell?.contains(cell);
  scrollBox.style.scrollPaddingTop = headerRow && !cellIsSticky ? `${headerRow.offsetHeight}px` : '';
  scrollBox.style.scrollPaddingLeft = pinnedColumnCell && !cellIsSticky ? `${pinnedColumnCell.offsetWidth}px` : '';
  // jsdom has no scrollIntoView; browsers and the Android WebView do.
  cell.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
}
