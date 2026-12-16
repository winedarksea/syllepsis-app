import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TableGridEditor } from './TableGridEditor';
import { forgetFirstColumnPins } from './tableFirstColumnPinMemory';
import { chooseTableMenuItem, tableMenuItem } from './tableGridMenuTestHelpers';

const TRIALS = [['Trial', 'Range'], ['Trial 10', '12 m'], ['Trial 11', '14 m']];

function renderGrid({ compact, memoryKey }: { compact: boolean; memoryKey?: string }) {
  const host = document.createElement('div');
  document.body.appendChild(host);
  const view = render(
    <TableGridEditor
      controlsHost={compact ? host : null}
      columnPinMemoryKey={memoryKey}
      rows={TRIALS}
      readOnly={false}
      updateRows={vi.fn()}
      onPasteError={vi.fn()}
    />,
  );
  return { host, view };
}

afterEach(() => {
  cleanup();
  document.body.innerHTML = '';
  forgetFirstColumnPins();
});

describe('TableGridEditor cell context', () => {
  it.each([true, false])('names the chosen cell in the toolbar (compact: %s)', (compact) => {
    const { host } = renderGrid({ compact });
    expect(screen.queryByTestId('table-cell-context-line')).toBeNull();

    fireEvent.focus(screen.getByDisplayValue('14 m'));
    expect(screen.getByTestId('table-cell-context-line').textContent).toBe('Trial 11 · Range');
    expect(host.querySelector('[aria-label="Table editing tools"]') !== null).toBe(compact);

    fireEvent.focus(screen.getByDisplayValue('12 m'));
    expect(screen.getByTestId('table-cell-context-line').textContent).toBe('Trial 10 · Range');
  });

  it('keeps the chosen cell, marked in the grid, while focus is elsewhere', () => {
    renderGrid({ compact: true });
    const cell = screen.getByDisplayValue('14 m');
    fireEvent.focus(cell);
    fireEvent.blur(cell, { relatedTarget: document.body });
    expect(screen.getByTestId('table-cell-context-line').textContent).toBe('Trial 11 · Range');
    expect(cell.closest('td')?.classList.contains('table-grid-cell--active')).toBe(true);
  });
});

describe('TableGridEditor Pin first column', () => {
  const gridArea = (container: HTMLElement) => container.querySelector('.table-editor-area');

  it('pins the first column and remembers the choice per note for the session', () => {
    const { view } = renderGrid({ compact: false, memoryKey: 'note-a' });
    chooseTableMenuItem('Table', 'Pin first column');
    expect(gridArea(view.container)?.classList.contains('table-editor-area--first-column-pinned')).toBe(true);
    view.unmount();

    const reopened = renderGrid({ compact: false, memoryKey: 'note-a' });
    expect(tableMenuItem('Table', 'Unpin first column')).toBeTruthy();
    expect(gridArea(reopened.view.container)?.classList.contains('table-editor-area--first-column-pinned')).toBe(true);
  });

  it('does not carry one note\'s pin to another note', () => {
    const { view } = renderGrid({ compact: false, memoryKey: 'note-a' });
    chooseTableMenuItem('Table', 'Pin first column');
    view.unmount();
    renderGrid({ compact: false, memoryKey: 'note-b' });
    expect(tableMenuItem('Table', 'Pin first column')).toBeTruthy();
  });
});
