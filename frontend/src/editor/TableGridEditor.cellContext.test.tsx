import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TableGridEditor } from './TableGridEditor';
import { forgetFirstColumnPins } from './tableFirstColumnPinMemory';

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

describe('TableGridEditor compact cell context', () => {
  it('swaps the compact tools for the focused cell context line', () => {
    const { host } = renderGrid({ compact: true });
    expect(host.querySelector('[aria-label="Table editing tools"]')).not.toBeNull();

    fireEvent.focus(screen.getByDisplayValue('14 m'));

    expect(screen.getByTestId('table-cell-context-line').textContent).toBe('Trial 11 · Range');
    expect(host.querySelector('[aria-label="Table editing tools"]')).toBeNull();
  });

  it('brings the tools back with Table tools, and again on a different cell shows the context', () => {
    const { host } = renderGrid({ compact: true });
    fireEvent.focus(screen.getByDisplayValue('14 m'));
    fireEvent.click(screen.getByRole('button', { name: 'Table tools' }));
    expect(host.querySelector('[aria-label="Table editing tools"]')).not.toBeNull();

    fireEvent.focus(screen.getByDisplayValue('12 m'));
    expect(screen.getByTestId('table-cell-context-line').textContent).toBe('Trial 10 · Range');
  });

  it('shows the tools again once focus leaves the grid', () => {
    renderGrid({ compact: true });
    const cell = screen.getByDisplayValue('14 m');
    fireEvent.focus(cell);
    fireEvent.blur(cell, { relatedTarget: document.body });
    expect(screen.queryByTestId('table-cell-context-line')).toBeNull();
    expect(screen.getByRole('group', { name: 'Table editing tools' })).toBeTruthy();
  });

  it('keeps the context line while focus moves between cells', () => {
    renderGrid({ compact: true });
    const from = screen.getByDisplayValue('14 m');
    const to = screen.getByDisplayValue('12 m');
    fireEvent.focus(from);
    fireEvent.blur(from, { relatedTarget: to });
    fireEvent.focus(to);
    expect(screen.getByTestId('table-cell-context-line').textContent).toBe('Trial 10 · Range');
  });

  it('never replaces the tools on wide layouts', () => {
    renderGrid({ compact: false });
    fireEvent.focus(screen.getByDisplayValue('14 m'));
    expect(screen.queryByTestId('table-cell-context-line')).toBeNull();
  });
});

describe('TableGridEditor Pin first column', () => {
  const pinButton = () => screen.getByRole('button', { name: 'Pin first column' });
  const gridArea = (container: HTMLElement) => container.querySelector('.table-editor-area');

  it('pins the first column and remembers the choice per note for the session', () => {
    const { view } = renderGrid({ compact: false, memoryKey: 'note-a' });
    expect(pinButton().getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(pinButton());
    expect(gridArea(view.container)?.classList.contains('table-editor-area--first-column-pinned')).toBe(true);
    view.unmount();

    const reopened = renderGrid({ compact: false, memoryKey: 'note-a' });
    expect(pinButton().getAttribute('aria-pressed')).toBe('true');
    expect(gridArea(reopened.view.container)?.classList.contains('table-editor-area--first-column-pinned')).toBe(true);
  });

  it('does not carry one note\'s pin to another note', () => {
    const { view } = renderGrid({ compact: false, memoryKey: 'note-a' });
    fireEvent.click(pinButton());
    view.unmount();
    renderGrid({ compact: false, memoryKey: 'note-b' });
    expect(pinButton().getAttribute('aria-pressed')).toBe('false');
  });
});
