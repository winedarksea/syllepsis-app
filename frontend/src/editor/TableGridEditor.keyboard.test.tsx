import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { navigationTarget } from './tableGridKeyboardNavigation';
import { GridHarness } from './tableGridTestHarness';

const THREE_BY_THREE = [['a1', 'b1', 'c1'], ['a2', 'b2', 'c2'], ['a3', 'b3', 'c3']];

/** Fires Tab on a cell; true when the grid let the browser move focus (default not prevented). */
function pressTab(cellValue: string, shiftKey = false): boolean {
  const cell = screen.getByDisplayValue(cellValue);
  cell.focus();
  return fireEvent.keyDown(cell, { key: 'Tab', shiftKey });
}

afterEach(cleanup);

describe('table grid Tab navigation', () => {
  it.each(['note', 'inline'] as const)('lets Tab leave a %s grid from its last cell', (variant) => {
    render(<GridHarness initialRows={THREE_BY_THREE} onRows={vi.fn()} variant={variant} />);
    expect(pressTab('c3')).toBe(true);
    expect(document.activeElement).toBe(screen.getByDisplayValue('c3'));
  });

  it.each(['note', 'inline'] as const)('lets Shift+Tab leave a %s grid from its first cell', (variant) => {
    render(<GridHarness initialRows={THREE_BY_THREE} onRows={vi.fn()} variant={variant} />);
    expect(pressTab('a1', true)).toBe(true);
  });

  it('lets both Tab directions leave a one-cell grid', () => {
    render(<GridHarness initialRows={[['only']]} onRows={vi.fn()} />);
    expect(pressTab('only')).toBe(true);
    expect(pressTab('only', true)).toBe(true);
  });

  it('keeps Tab inside the grid between cells, wrapping to the next row', () => {
    render(<GridHarness initialRows={THREE_BY_THREE} onRows={vi.fn()} />);
    expect(pressTab('c1')).toBe(false);
    expect(document.activeElement).toBe(screen.getByDisplayValue('a2'));
    expect(pressTab('a2', true)).toBe(false);
    expect(document.activeElement).toBe(screen.getByDisplayValue('c1'));
  });
});

describe('navigationTarget', () => {
  it('returns no target for Tab at the grid edges and clamps arrows', () => {
    const lastCell = { row: 2, column: 2 };
    expect(navigationTarget({ key: 'Tab', shiftKey: false }, lastCell, 3, 3)).toBeNull();
    expect(navigationTarget({ key: 'Tab', shiftKey: true }, { row: 0, column: 0 }, 3, 3)).toBeNull();
    expect(navigationTarget({ key: 'ArrowRight', shiftKey: false }, lastCell, 3, 3)).toEqual(lastCell);
    expect(navigationTarget({ key: 'Enter', shiftKey: false }, lastCell, 3, 3)).toBeNull();
  });
});
