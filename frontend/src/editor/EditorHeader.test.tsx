import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { EditorHeader, type EditorHeaderProps } from './EditorHeader';

afterEach(cleanup);

function renderCompactHeader(overrides: Partial<EditorHeaderProps> = {}) {
  const props: EditorHeaderProps = {
    compact: true,
    mode: 'edit',
    modeDisabled: false,
    onModeChange: vi.fn(),
    onBack: vi.fn(),
    onPrevious: vi.fn(),
    onNext: vi.fn(),
    hasPrevious: false,
    hasNext: false,
    onFind: vi.fn(),
    onCommentary: vi.fn(),
    commentaryCount: 0,
    onFocus: vi.fn(),
    focusMode: false,
    dirty: false,
    saving: false,
    onSave: vi.fn(),
    onMerge: vi.fn(),
    mergeDisabled: false,
    mergeTitle: 'Merge another note into this note',
    onFork: vi.fn(),
    forkDisabled: false,
    forking: false,
    onSplit: vi.fn(),
    splitDisabled: false,
    splitTitle: 'Split this note',
    onAiTools: vi.fn(),
    onDelete: vi.fn(),
    ...overrides,
  };
  return { ...render(<EditorHeader {...props} />), props };
}

describe('EditorHeader compact mode picker', () => {
  it('shows the current mode and marks it selected in the dropdown', () => {
    renderCompactHeader();

    fireEvent.click(screen.getAllByRole('button', { name: 'Note mode: Edit' })[0]);

    expect(screen.getByRole('menuitemradio', { name: 'Edit' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByRole('menuitemradio', { name: 'Read' }).getAttribute('aria-checked')).toBe('false');
    expect(screen.getByRole('menuitemradio', { name: 'Source' }).getAttribute('aria-checked')).toBe('false');
  });

  it('passes the selected mode through the existing transition callback', () => {
    const { props, getByRole } = renderCompactHeader();

    fireEvent.click(getByRole('button', { name: 'Note mode: Edit' }));
    fireEvent.click(getByRole('menuitemradio', { name: 'Source' }));

    expect(props.onModeChange).toHaveBeenCalledWith('source');
  });
});
