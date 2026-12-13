// Brings a focused cell fully into view inside the grid's scroll box, both axes, clear of the
// sticky header row and the pinned first column, which would otherwise sit on top of it. The
// sticky sizes become the box's scroll-padding, so the browser's own focus and keyboard-resize
// scrolling (which can run after the focus event) also stops short of the sticky cells.

interface StickyEdges { headerRow: HTMLElement | null; pinnedColumnCell: HTMLElement | null }

export function scrollCellClearOfStickyEdges(
  scrollBox: HTMLElement, cell: HTMLElement, { headerRow, pinnedColumnCell }: StickyEdges,
) {
  // Per axis: a cell sticky on one axis still scrolls on the other, so it must stay clear of the
  // other axis's sticky cells (a pinned row label below the header, a header cell right of the
  // pinned corner). Only on its own sticky axis is the padding dropped: it can never sit under it.
  const cellIsStickyVertically = !!headerRow?.contains(cell);
  const cellIsStickyHorizontally = !!pinnedColumnCell?.contains(cell);
  scrollBox.style.scrollPaddingTop = headerRow && !cellIsStickyVertically ? `${headerRow.offsetHeight}px` : '';
  scrollBox.style.scrollPaddingLeft = pinnedColumnCell && !cellIsStickyHorizontally
    ? `${pinnedColumnCell.offsetWidth}px` : '';
  // jsdom has no scrollIntoView; browsers and the Android WebView do.
  cell.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
}
