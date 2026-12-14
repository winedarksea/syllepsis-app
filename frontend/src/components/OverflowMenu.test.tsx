import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { dispatchBackPress, hasBackLayers } from '../lib/backLayers';
import { OverflowMenu, type OverflowMenuAnyEntry, type OverflowMenuEntry } from './OverflowMenu';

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

function openMenu(trigger: HTMLElement, menuName = 'Note actions') {
  fireEvent.click(trigger);
  return screen.getByRole('menu', { name: menuName });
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

  it('renders radio items in a labelled group with aria-checked and arrow navigation across groups', () => {
    const onPickCreated = vi.fn();
    const items: OverflowMenuAnyEntry[] = [
      {
        type: 'group',
        key: 'field',
        label: 'Sort by',
        items: [
          { type: 'radio', key: 'updated', label: 'Updated', checked: true, onSelect: vi.fn() },
          { type: 'radio', key: 'created', label: 'Created', checked: false, onSelect: onPickCreated },
        ],
      },
      { type: 'separator', key: 'divider' },
      { key: 'reset', label: 'Reset', onSelect: vi.fn() },
    ];
    render(<OverflowMenu items={items} triggerAriaLabel="Sort" menuAriaLabel="Sort options" />);
    const trigger = screen.getByRole('button', { name: 'Sort' });
    const menu = openMenu(trigger, 'Sort options');

    const group = screen.getByRole('group', { name: 'Sort by' });
    const updated = screen.getByRole('menuitemradio', { name: 'Updated' });
    const created = screen.getByRole('menuitemradio', { name: 'Created' });
    expect(group.contains(updated)).toBe(true);
    expect(updated.getAttribute('aria-checked')).toBe('true');
    expect(created.getAttribute('aria-checked')).toBe('false');
    expect(document.activeElement).toBe(updated);

    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(created);
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Reset' }));

    fireEvent.click(created);
    expect(onPickCreated).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it('wraps Home, End and ArrowUp across groups and skips a disabled radio', () => {
    const items: OverflowMenuAnyEntry[] = [
      {
        type: 'group',
        key: 'first',
        label: 'First',
        items: [
          { type: 'radio', key: 'one', label: 'One', checked: true, onSelect: vi.fn() },
          { type: 'radio', key: 'two', label: 'Two', checked: false, onSelect: vi.fn(), disabled: true },
        ],
      },
      { type: 'separator', key: 'divider' },
      {
        type: 'group',
        key: 'second',
        label: 'Second',
        items: [
          { type: 'radio', key: 'three', label: 'Three', checked: false, onSelect: vi.fn() },
          { type: 'radio', key: 'four', label: 'Four', checked: true, onSelect: vi.fn() },
        ],
      },
    ];
    render(<OverflowMenu items={items} triggerAriaLabel="Choose" menuAriaLabel="Choices" />);
    const menu = openMenu(screen.getByRole('button', { name: 'Choose' }), 'Choices');
    const radio = (name: string) => screen.getByRole('menuitemradio', { name });

    expect(document.activeElement).toBe(radio('One'));
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(radio('Three'));
    fireEvent.keyDown(menu, { key: 'ArrowUp' });
    expect(document.activeElement).toBe(radio('One'));
    fireEvent.keyDown(menu, { key: 'ArrowUp' });
    expect(document.activeElement).toBe(radio('Four'));
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(radio('One'));
    fireEvent.keyDown(menu, { key: 'End' });
    expect(document.activeElement).toBe(radio('Four'));
    fireEvent.keyDown(menu, { key: 'Home' });
    expect(document.activeElement).toBe(radio('One'));
  });

  it('keeps focus where the user moved it when the host re-renders', () => {
    const items: OverflowMenuEntry[] = [
      { key: 'rename', label: 'Rename', onSelect: vi.fn() },
      { key: 'export', label: 'Export', onSelect: vi.fn() },
    ];
    const renderMenuWithItems = () => (
      <OverflowMenu items={[...items]} triggerAriaLabel="More actions" menuAriaLabel="Note actions" />
    );
    const { rerender } = render(renderMenuWithItems());
    const menu = openMenu(screen.getByRole('button', { name: 'More actions' }));
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Export' }));
    rerender(renderMenuWithItems());
    expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Export' }));
  });

  it('closes on Android Back and refocuses its trigger, then stops taking Back', () => {
    const { trigger } = renderMenu();
    openMenu(trigger);
    expect(hasBackLayers()).toBe(true);
    act(() => { dispatchBackPress(); });
    expect(screen.queryByRole('menu', { name: 'Note actions' })).toBeNull();
    expect(document.activeElement).toBe(trigger);
    expect(hasBackLayers()).toBe(false);
  });
});
