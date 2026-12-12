import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TableGridEditor } from './TableGridEditor';
import { deleteRowAt } from './tableGridOperations';

function GridHarness({ initialRows, readOnly = false, onRows, variant }: {
  initialRows: string[][];
  readOnly?: boolean;
  onRows: (rows: string[][]) => void;
  variant?: 'note' | 'inline';
}) {
  const [rows, setRows] = useState(initialRows);
  return (
    <TableGridEditor
      rows={rows}
      variant={variant}
      readOnly={readOnly}
      updateRows={(transform) => setRows((previous) => {
        const next = transform(previous);
        onRows(next);
        return next;
      })}
      onPasteError={vi.fn()}
    />
  );
}

function pasteInto(element: Element, text: string) {
  fireEvent.paste(element, { clipboardData: { getData: () => text } });
}

afterEach(cleanup);

describe('TableGridEditor paste', () => {
  it('fills a pasted grid in from the focused cell instead of replacing the table', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={[['a', 'b'], ['c', 'd'], ['e', 'f']]} onRows={onRows} />);

    pasteInto(screen.getByDisplayValue('d'), 'X\tY\nZ\tW');

    expect(onRows).toHaveBeenLastCalledWith([
      ['a', 'b', ''],
      ['c', 'X', 'Y'],
      ['e', 'Z', 'W'],
    ]);
  });

  it('leaves single-line text to the cell input', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={[['a', 'b']]} onRows={onRows} />);

    pasteInto(screen.getByDisplayValue('a'), 'plain, text');

    expect(onRows).not.toHaveBeenCalled();
  });

  it('does not change a read-only table', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={[['a', 'b']]} readOnly onRows={onRows} />);

    pasteInto(screen.getByDisplayValue('a'), 'X\tY\nZ\tW');
    fireEvent.click(screen.getByRole('button', { name: '+ Row' }));

    expect(onRows).not.toHaveBeenCalled();
  });
});

describe('TableGridEditor rows and columns at the focused cell', () => {
  const startingRows = [['a', 'b'], ['c', 'd'], ['e', 'f']];

  function renderFocusedOn(cellValue: string) {
    const onRows = vi.fn();
    render(<GridHarness initialRows={startingRows} onRows={onRows} />);
    fireEvent.focus(screen.getByDisplayValue(cellValue));
    return onRows;
  }

  it('keeps the at-cell controls disabled until a cell has focus', () => {
    render(<GridHarness initialRows={startingRows} onRows={vi.fn()} />);
    for (const name of ['Insert row below', 'Delete row', 'Insert column right', 'Delete column']) {
      expect((screen.getByRole('button', { name }) as HTMLButtonElement).disabled).toBe(true);
    }
  });

  it('inserts a row below the focused cell', () => {
    const onRows = renderFocusedOn('c');
    fireEvent.click(screen.getByRole('button', { name: 'Insert row below' }));
    expect(onRows).toHaveBeenLastCalledWith([['a', 'b'], ['c', 'd'], ['', ''], ['e', 'f']]);
  });

  it('deletes the focused cell row', () => {
    const onRows = renderFocusedOn('c');
    fireEvent.click(screen.getByRole('button', { name: 'Delete row' }));
    expect(onRows).toHaveBeenLastCalledWith([['a', 'b'], ['e', 'f']]);
  });

  it('inserts a column right of the focused cell', () => {
    const onRows = renderFocusedOn('a');
    fireEvent.click(screen.getByRole('button', { name: 'Insert column right' }));
    expect(onRows).toHaveBeenLastCalledWith([['a', '', 'b'], ['c', '', 'd'], ['e', '', 'f']]);
  });

  it('deletes the focused cell column', () => {
    const onRows = renderFocusedOn('d');
    fireEvent.click(screen.getByRole('button', { name: 'Delete column' }));
    expect(onRows).toHaveBeenLastCalledWith([['a'], ['c'], ['e']]);
  });

  it('deletes the first row of a table note', () => {
    const onRows = renderFocusedOn('a');
    fireEvent.click(screen.getByRole('button', { name: 'Delete row' }));
    expect(onRows).toHaveBeenLastCalledWith([['c', 'd'], ['e', 'f']]);
  });

  it('never deletes the header row of a pipe table', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={startingRows} onRows={onRows} variant="inline" />);
    fireEvent.focus(screen.getByDisplayValue('a'));
    expect((screen.getByRole('button', { name: 'Delete row' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.focus(screen.getByDisplayValue('c'));
    expect((screen.getByRole('button', { name: 'Delete row' }) as HTMLButtonElement).disabled).toBe(false);
    // The operation guards the header itself, not only the button.
    expect(deleteRowAt(startingRows, 0, true)).toBe(startingRows);
  });

  it('ignores a cell edit whose row is gone after an outside shrink', () => {
    const transforms: Array<(rows: string[][]) => string[][]> = [];
    render(
      <TableGridEditor
        rows={startingRows}
        readOnly={false}
        updateRows={(transform) => { transforms.push(transform); }}
        onPasteError={vi.fn()}
      />,
    );
    fireEvent.change(screen.getByDisplayValue('e'), { target: { value: 'edited' } });
    // The edit is applied to rows an undo has since shrunk to one row.
    const shrunkRows = [['a', 'b']];
    expect(transforms.at(-1)!(shrunkRows)).toBe(shrunkRows);
  });

  it('never deletes the last column', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={[['only'], ['cell']]} onRows={onRows} />);
    fireEvent.focus(screen.getByDisplayValue('only'));
    expect((screen.getByRole('button', { name: 'Delete column' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('keeps arrow navigation inside its own grid when two grids share a page', () => {
    render(
      <>
        <GridHarness initialRows={[['first-a'], ['first-b']]} onRows={vi.fn()} />
        <GridHarness initialRows={[['second-a'], ['second-b']]} onRows={vi.fn()} />
      </>,
    );
    const secondGridTop = screen.getByDisplayValue('second-a');
    secondGridTop.focus();
    fireEvent.keyDown(secondGridTop, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(screen.getByDisplayValue('second-b'));
  });
});
