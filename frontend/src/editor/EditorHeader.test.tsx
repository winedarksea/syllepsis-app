import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { APP_SHORTCUTS, formatShortcutForTooltip } from '../lib/appShortcuts';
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
    structureMenuItems: [{ key: 'split', label: 'Split', onSelect: vi.fn(), title: 'Split this note' }],
    onAiTools: vi.fn(),
    onDelete: vi.fn(),
    ...overrides,
  };
  return { ...render(<EditorHeader {...props} />), props };
}

describe('EditorHeader compact mode picker', () => {
  it('puts compact note navigation before save and overflow actions', () => {
    renderCompactHeader({ dirty: true });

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

  it('shows Save only while there is something to save, keeping one control across dirty and saving', () => {
    const { props, rerender } = renderCompactHeader();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();

    rerender(<EditorHeader {...props} dirty />);
    const save = screen.getByRole<HTMLButtonElement>('button', { name: 'Save' });
    expect(save.disabled).toBe(false);
    expect(save.textContent).toBe('save');

    rerender(<EditorHeader {...props} dirty saving />);
    expect(screen.getByRole('button', { name: 'Saving…' })).toBe(save);
    expect(save.disabled).toBe(true);
    expect(save.textContent).toBe('progress_activity');

    rerender(<EditorHeader {...props} />);
    expect(screen.queryByRole('button', { name: /^Sav/ })).toBeNull();
  });

  it('names the Save shortcut in its tooltip on wide screens', () => {
    renderCompactHeader({ compact: false, dirty: true });
    expect(screen.getByRole('button', { name: 'Save' }).title)
      .toBe(`Save (${formatShortcutForTooltip(APP_SHORTCUTS.saveNote.id)})`);
  });

  it('keeps Save after a failed save so it can be retried', () => {
    renderCompactHeader({ dirty: true, saveFailed: true });
    expect(screen.getByRole('button', { name: 'Save' })).toBeTruthy();
  });

  it('moves keyboard focus to More when a pressed Save hides on success', () => {
    const { props, rerender } = renderCompactHeader({ dirty: true });
    const save = screen.getByRole('button', { name: 'Save' });
    save.focus();
    fireEvent.click(save);
    rerender(<EditorHeader {...props} dirty={false} />);
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'More editor actions' }));
  });

  it('leaves focus alone when the person moved on before Save hid', () => {
    const { props, rerender } = renderCompactHeader({ dirty: true });
    const save = screen.getByRole('button', { name: 'Save' });
    save.focus();
    fireEvent.click(save);
    const back = screen.getByRole('button', { name: 'Back to Notebox' });
    back.focus();
    rerender(<EditorHeader {...props} dirty={false} />);
    expect(document.activeElement).toBe(back);
  });

  it('leaves focus alone when the person clicked away while Save stayed visible', () => {
    const { props, rerender } = renderCompactHeader({ dirty: true });
    const save = screen.getByRole('button', { name: 'Save' });
    save.focus();
    fireEvent.click(save);
    // Typing continued during the save, so Save stays; then a click on blank page space.
    rerender(<EditorHeader {...props} dirty saving />);
    fireEvent.pointerDown(document.body);
    save.blur();
    rerender(<EditorHeader {...props} dirty={false} />);
    expect(document.activeElement).toBe(document.body);
  });

  it('leaves focus alone when a key was pressed after Save', () => {
    const { props, rerender } = renderCompactHeader({ dirty: true });
    const save = screen.getByRole('button', { name: 'Save' });
    save.focus();
    fireEvent.click(save);
    fireEvent.keyDown(save, { key: 'Tab' });
    save.blur();
    rerender(<EditorHeader {...props} dirty={false} />);
    expect(document.activeElement).toBe(document.body);
  });

  it('leaves focus alone once focus moved from Save to another control', () => {
    const { props, rerender } = renderCompactHeader({ dirty: true });
    const save = screen.getByRole('button', { name: 'Save' });
    save.focus();
    fireEvent.click(save);
    const back = screen.getByRole('button', { name: 'Back to Notebox' });
    back.focus();
    back.blur();
    rerender(<EditorHeader {...props} dirty={false} />);
    expect(document.activeElement).toBe(document.body);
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
