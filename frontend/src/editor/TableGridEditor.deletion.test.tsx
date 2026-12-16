import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useToastStore } from '../lib/toastStore';
import { chooseTableMenuItem, tableMenuItem } from './tableGridMenuTestHelpers';
import { GridHarness } from './tableGridTestHarness';

const STARTING_ROWS = [['a', 'b'], ['c', 'd'], ['e', 'f']];

function deletionPreviewCellValues(): string[] {
  return Array.from(document.querySelectorAll<HTMLInputElement>('.table-grid-cell--deletion-preview input'))
    .map((input) => input.value);
}

function pressLatestToastUndo() {
  const toast = useToastStore.getState().queuedToasts.at(-1);
  expect(toast?.action?.label).toBe('Undo');
  act(() => toast!.action!.onAction());
}

beforeEach(() => {
  useToastStore.getState().dismissAllToasts();
});

afterEach(() => {
  cleanup();
  useToastStore.getState().dismissAllToasts();
});

describe('table grid deletion preview', () => {
  it('names the last row and highlights it while its delete item is hovered or focused', () => {
    render(<GridHarness initialRows={STARTING_ROWS} onRows={vi.fn()} />);
    const deleteLastRow = tableMenuItem('Table', 'Delete last row “e”');
    fireEvent.mouseEnter(deleteLastRow);
    expect(deletionPreviewCellValues()).toEqual(['e', 'f']);
    fireEvent.mouseLeave(deleteLastRow);
    expect(deletionPreviewCellValues()).toEqual([]);
    fireEvent.focus(deleteLastRow);
    expect(deletionPreviewCellValues()).toEqual(['e', 'f']);
    fireEvent.blur(deleteLastRow);
    expect(deletionPreviewCellValues()).toEqual([]);
  });

  it('ends the highlight when the menu closes under it', () => {
    render(<GridHarness initialRows={STARTING_ROWS} onRows={vi.fn()} />);
    fireEvent.mouseEnter(tableMenuItem('Table', 'Delete last row “e”'));
    expect(deletionPreviewCellValues()).toEqual(['e', 'f']);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(deletionPreviewCellValues()).toEqual([]);
  });

  it('names the chosen column and highlights it while its delete item is hovered', () => {
    render(<GridHarness initialRows={STARTING_ROWS} onRows={vi.fn()} />);
    fireEvent.focus(screen.getByDisplayValue('d'));
    fireEvent.mouseEnter(tableMenuItem('Column', 'Delete column “b”'));
    expect(deletionPreviewCellValues()).toEqual(['b', 'd', 'f']);
  });

  it('shows no preview for a delete that is not allowed', () => {
    render(<GridHarness initialRows={STARTING_ROWS} onRows={vi.fn()} variant="inline" />);
    fireEvent.focus(screen.getByDisplayValue('a'));
    const deleteHeader = tableMenuItem('Row', 'The header row cannot be deleted');
    expect(deleteHeader.disabled).toBe(true);
    fireEvent.click(deleteHeader);
    expect(deletionPreviewCellValues()).toEqual([]);
  });
});

describe('table grid deletion undo', () => {
  it('restores a deleted last row from the toast', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={STARTING_ROWS} onRows={onRows} />);
    chooseTableMenuItem('Table', /^Delete last row/);
    expect(onRows).toHaveBeenLastCalledWith([['a', 'b'], ['c', 'd']]);
    expect(useToastStore.getState().queuedToasts.at(-1)?.message).toBe('Deleted row 3');

    pressLatestToastUndo();
    expect(onRows).toHaveBeenLastCalledWith(STARTING_ROWS);
  });

  it('keeps edits made after the delete when the row is restored', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={STARTING_ROWS} onRows={onRows} />);
    fireEvent.focus(screen.getByDisplayValue('c'));
    chooseTableMenuItem('Row', /^Delete row/);
    fireEvent.change(screen.getByDisplayValue('e'), { target: { value: 'edited after delete' } });

    pressLatestToastUndo();
    expect(onRows).toHaveBeenLastCalledWith([['a', 'b'], ['c', 'd'], ['edited after delete', 'f']]);
  });

  it('restores a deleted column at its index and reports it as a restored column', () => {
    const onRows = vi.fn();
    const onColumnChange = vi.fn();
    render(<GridHarness initialRows={STARTING_ROWS} onRows={onRows} onColumnChange={onColumnChange} />);
    fireEvent.focus(screen.getByDisplayValue('a'));
    chooseTableMenuItem('Column', /^Delete column/);
    expect(onRows).toHaveBeenLastCalledWith([['b'], ['d'], ['f']]);
    expect(onColumnChange).toHaveBeenLastCalledWith({ kind: 'delete', columnIndex: 0 });

    pressLatestToastUndo();
    expect(onRows).toHaveBeenLastCalledWith(STARTING_ROWS);
    expect(onColumnChange).toHaveBeenLastCalledWith({ kind: 'restore_deleted', columnIndex: 0 });
  });

  it('keeps only the latest delete undoable, so an undo never lands at a stale index', () => {
    const onRows = vi.fn();
    render(<GridHarness initialRows={[['A'], ['B'], ['C'], ['D']]} onRows={onRows} />);
    fireEvent.focus(screen.getByDisplayValue('B'));
    chooseTableMenuItem('Row', /^Delete row/);
    const firstDeleteToast = useToastStore.getState().queuedToasts.at(-1)!;
    fireEvent.focus(screen.getByDisplayValue('A'));
    chooseTableMenuItem('Row', /^Delete row/);
    expect(useToastStore.getState().queuedToasts.map((toast) => toast.message)).toEqual(['Deleted row 1']);

    // Even a reference kept from before it was withdrawn cannot put B back between C and D.
    onRows.mockClear();
    act(() => firstDeleteToast.action!.onAction());
    expect(onRows).not.toHaveBeenCalled();
    pressLatestToastUndo();
    expect(onRows).toHaveBeenLastCalledWith([['A'], ['C'], ['D']]);
  });

  it('withdraws the undo toast when another structural change moves the rows', () => {
    render(<GridHarness initialRows={STARTING_ROWS} onRows={vi.fn()} />);
    chooseTableMenuItem('Table', /^Delete last column/);
    expect(useToastStore.getState().queuedToasts).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: 'Add row' }));
    expect(useToastStore.getState().queuedToasts).toHaveLength(0);
  });

  it('keeps the undo toast across cell edits, which move nothing', () => {
    render(<GridHarness initialRows={STARTING_ROWS} onRows={vi.fn()} />);
    chooseTableMenuItem('Table', /^Delete last row/);
    fireEvent.change(screen.getByDisplayValue('a'), { target: { value: 'typed' } });
    expect(useToastStore.getState().queuedToasts).toHaveLength(1);
  });

  it('withdraws its undo toast when the grid unmounts, so undo cannot reach another note', () => {
    const { unmount } = render(<GridHarness initialRows={STARTING_ROWS} onRows={vi.fn()} />);
    chooseTableMenuItem('Table', /^Delete last column/);
    expect(useToastStore.getState().queuedToasts).toHaveLength(1);
    unmount();
    expect(useToastStore.getState().queuedToasts).toHaveLength(0);
  });

  it('does not restore into a table that has become read-only', () => {
    const onRows = vi.fn();
    const { rerender } = render(<GridHarness initialRows={STARTING_ROWS} onRows={onRows} />);
    chooseTableMenuItem('Table', /^Delete last row/);
    const toast = useToastStore.getState().queuedToasts.at(-1)!;
    rerender(<GridHarness initialRows={STARTING_ROWS} onRows={onRows} readOnly />);
    onRows.mockClear();
    act(() => toast.action!.onAction());
    expect(onRows).not.toHaveBeenCalled();
  });
});
