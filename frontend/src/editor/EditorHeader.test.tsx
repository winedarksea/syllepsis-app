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
  it('puts compact note navigation before save and overflow actions', () => {
    renderCompactHeader();

    const header = document.querySelector('.editor-header');
    expect(header).toBeTruthy();
    const back = screen.getByRole('button', { name: 'Back to Notebox' });
    expect(back.textContent).toBe('arrow_back');
    expect(screen.queryByRole('button', { name: 'Open navigation' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Note mode: Edit' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Save' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'More editor actions' })).toBeTruthy();

    const controls = Array.from(header!.querySelectorAll('button')).map((button) =>
      button.getAttribute('aria-label') ?? button.textContent?.trim(),
    );
    expect(controls.slice(0, 4)).toEqual(['Back to Notebox', 'Note mode: Edit', 'Save', 'More editor actions']);
  });

  it('keeps a dirty Save action visible with its existing callback', () => {
    const { props } = renderCompactHeader({ dirty: true });

    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    expect(props.onSave).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: 'Save' }).classList.contains('is-dirty')).toBe(true);
  });

  it('uses the same Save control slot for clean, dirty and saving states', () => {
    const { props, rerender } = renderCompactHeader();
    const save = screen.getByRole<HTMLButtonElement>('button', { name: 'Save' });
    expect(save.disabled).toBe(true);
    expect(save.textContent).toBe('save');

    rerender(<EditorHeader {...props} dirty />);
    expect(screen.getByRole('button', { name: 'Save' })).toBe(save);
    expect(save.disabled).toBe(false);

    rerender(<EditorHeader {...props} dirty saving />);
    expect(screen.getByRole('button', { name: 'Saving…' })).toBe(save);
    expect(save.disabled).toBe(true);
    expect(save.textContent).toBe('progress_activity');
  });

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
