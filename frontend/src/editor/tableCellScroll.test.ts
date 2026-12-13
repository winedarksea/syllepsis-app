import { describe, expect, it, vi } from 'vitest';
import { scrollCellClearOfStickyEdges } from './tableCellScroll';

function stickyElement(size: { offsetHeight?: number; offsetWidth?: number }) {
  const element = document.createElement('div');
  Object.defineProperties(element, {
    offsetHeight: { value: size.offsetHeight ?? 0 },
    offsetWidth: { value: size.offsetWidth ?? 0 },
  });
  return element;
}

describe('scrollCellClearOfStickyEdges', () => {
  it('pads the scroll box by the sticky header and pinned column, then scrolls the cell in', () => {
    const scrollBox = document.createElement('div');
    const cell = document.createElement('input');
    cell.scrollIntoView = vi.fn();
    scrollCellClearOfStickyEdges(scrollBox, cell, {
      headerRow: stickyElement({ offsetHeight: 40 }),
      pinnedColumnCell: stickyElement({ offsetWidth: 120 }),
    });
    expect(scrollBox.style.scrollPaddingTop).toBe('40px');
    expect(scrollBox.style.scrollPaddingLeft).toBe('120px');
    expect(cell.scrollIntoView).toHaveBeenCalledWith({ block: 'nearest', inline: 'nearest' });
  });

  it('drops the padding for a cell that is itself sticky', () => {
    const scrollBox = document.createElement('div');
    const headerRow = stickyElement({ offsetHeight: 40 });
    const headerCell = document.createElement('input');
    headerRow.appendChild(headerCell);
    scrollBox.style.scrollPaddingTop = '40px';
    scrollCellClearOfStickyEdges(scrollBox, headerCell, { headerRow, pinnedColumnCell: null });
    expect(scrollBox.style.scrollPaddingTop).toBe('');
  });
});
