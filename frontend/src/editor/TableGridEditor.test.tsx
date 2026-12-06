import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TableGridEditor } from './TableGridEditor';

function GridHarness({ initialRows, readOnly = false, onRows }: {
  initialRows: string[][];
  readOnly?: boolean;
  onRows: (rows: string[][]) => void;
}) {
  const [rows, setRows] = useState(initialRows);
  return (
    <TableGridEditor
      rows={rows}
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
