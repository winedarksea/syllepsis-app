import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NoteboxSelectionBar } from './NoteboxSelectionBar';

afterEach(cleanup);

function renderBar(selectedCount: number) {
  const props = {
    allListedSelected: false,
    running: false,
    onSelectAll: vi.fn(),
    onAction: vi.fn(),
    onCompare: vi.fn(),
    onDone: vi.fn(),
  };
  return render(<NoteboxSelectionBar selectedCount={selectedCount} {...props} />);
}

describe('NoteboxSelectionBar', () => {
  it('announces each selection count change through one polite live region', () => {
    const { rerender } = renderBar(0);
    const countRegion = screen.getByRole('status');
    expect(countRegion.getAttribute('aria-live')).toBe('polite');
    expect(countRegion.textContent).toBe('0 selected');

    rerender(<NoteboxSelectionBar selectedCount={1} allListedSelected={false} running={false}
      onSelectAll={vi.fn()} onAction={vi.fn()} onCompare={vi.fn()} onDone={vi.fn()} />);
    expect(screen.getByRole('status')).toBe(countRegion);
    expect(countRegion.textContent).toBe('1 selected');

    rerender(<NoteboxSelectionBar selectedCount={2} allListedSelected={false} running={false}
      onSelectAll={vi.fn()} onAction={vi.fn()} onCompare={vi.fn()} onDone={vi.fn()} />);
    expect(countRegion.textContent).toBe('2 selected');
  });
});
