import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { OverflowMenu, type OverflowMenuEntry } from './OverflowMenu';

afterEach(cleanup);

function renderMenu() {
  const onRename = vi.fn();
  const onDelete = vi.fn();
  const items: OverflowMenuEntry[] = [
    { key: 'rename', label: 'Rename', icon: 'edit', onSelect: onRename },
    { key: 'archive', label: 'Archive', onSelect: vi.fn(), disabled: true, title: 'Nothing to archive' },
    { key: 'export', label: 'Export', onSelect: vi.fn() },
    { type: 'separator', key: 'divider' },
    { key: 'delete', label: 'Delete', onSelect: onDelete, danger: true },
  ];
  render(
    <>
      <button type="button">Elsewhere</button>
      <OverflowMenu items={items} triggerAriaLabel="More actions" menuAriaLabel="Note actions" />
    </>,
  );
  const trigger = screen.getByRole('button', { name: 'More actions' });
  return { trigger, onRename, onDelete };
}

function openMenu(trigger: HTMLElement) {
  fireEvent.click(trigger);
  return screen.getByRole('menu', { name: 'Note actions' });
}

describe('OverflowMenu', () => {
  it('opens on the first enabled item and reflects state on the trigger', () => {
    const { trigger } = renderMenu();
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    const menu = openMenu(trigger);
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    expect(trigger.getAttribute('aria-controls')).toBe(menu.id);
    expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Rename' }));
    expect(screen.getAllByRole('separator')).toHaveLength(1);
    expect(screen.getByRole('menuitem', { name: 'Delete' }).classList.contains('is-danger')).toBe(true);
  });

  it('moves between enabled items with arrows, Home and End, wrapping around', () => {
    const { trigger } = renderMenu();
    const menu = openMenu(trigger);
    const focusedLabel = () => document.activeElement?.querySelector('.overflow-menu-item-label')?.textContent;

    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(focusedLabel()).toBe('Export');
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(focusedLabel()).toBe('Delete');
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(focusedLabel()).toBe('Rename');
    fireEvent.keyDown(menu, { key: 'ArrowUp' });
    expect(focusedLabel()).toBe('Delete');
    fireEvent.keyDown(menu, { key: 'Home' });
    expect(focusedLabel()).toBe('Rename');
    fireEvent.keyDown(menu, { key: 'End' });
    expect(focusedLabel()).toBe('Delete');
  });

  it('closes on Escape and returns focus to the trigger', () => {
    const { trigger } = renderMenu();
    openMenu(trigger);
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it('closes on a pointer press outside', () => {
    const { trigger } = renderMenu();
    openMenu(trigger);
    fireEvent.pointerDown(screen.getByRole('button', { name: 'Elsewhere' }));
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('runs the chosen item after closing and refocusing the trigger', () => {
    const { trigger, onDelete } = renderMenu();
    openMenu(trigger);
    fireEvent.click(screen.getByRole('menuitem', { name: 'Delete' }));
    expect(onDelete).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it('toggles closed from the trigger', () => {
    const { trigger } = renderMenu();
    openMenu(trigger);
    fireEvent.click(trigger);
    expect(screen.queryByRole('menu')).toBeNull();
  });
});
