import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ListSortMenu } from './ListSortMenu';

afterEach(cleanup);

describe('ListSortMenu', () => {
  it('shows the order on the trigger and checks the current field and direction', () => {
    render(<ListSortMenu order={{ field: 'updated', direction: 'desc' }} onChange={vi.fn()} />);
    const trigger = screen.getByRole('button', { name: 'Sorted by updated, latest first' });
    expect(trigger.textContent).toContain('Updated ↓');

    fireEvent.click(trigger);
    expect(screen.getByRole('menu', { name: 'Sort order' })).toBeTruthy();
    expect(screen.getByRole('menuitemradio', { name: 'Updated' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByRole('menuitemradio', { name: 'Latest first' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByRole('menuitemradio', { name: 'Earliest first' }).getAttribute('aria-checked')).toBe('false');
    expect(screen.getByRole('group', { name: 'Sort by' })).toBeTruthy();
    expect(screen.getByRole('group', { name: 'Order' })).toBeTruthy();
  });

  it('reports a new field, keeping the direction between dates', () => {
    const onChange = vi.fn();
    render(<ListSortMenu order={{ field: 'updated', direction: 'asc' }} onChange={onChange} />);
    fireEvent.click(screen.getByRole('button', { name: 'Sorted by updated, earliest first' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Due' }));
    expect(onChange).toHaveBeenCalledWith({ field: 'due', direction: 'asc' });
  });

  it('switches to title A–Z and labels its directions alphabetically', () => {
    const onChange = vi.fn();
    const { rerender } = render(<ListSortMenu order={{ field: 'updated', direction: 'desc' }} onChange={onChange} />);
    fireEvent.click(screen.getByRole('button', { name: 'Sorted by updated, latest first' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Title' }));
    expect(onChange).toHaveBeenCalledWith({ field: 'title', direction: 'asc' });

    rerender(<ListSortMenu order={{ field: 'title', direction: 'asc' }} onChange={onChange} />);
    const trigger = screen.getByRole('button', { name: 'Sorted by title, A to Z' });
    expect(trigger.textContent).toContain('Title A–Z');
    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Z–A' }));
    expect(onChange).toHaveBeenLastCalledWith({ field: 'title', direction: 'desc' });
  });

  it('does not report re-picking the current choice', () => {
    const onChange = vi.fn();
    render(<ListSortMenu order={{ field: 'updated', direction: 'desc' }} onChange={onChange} />);
    fireEvent.click(screen.getByRole('button', { name: 'Sorted by updated, latest first' }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Updated' }));
    expect(onChange).not.toHaveBeenCalled();
  });

  it('offers only the available fields, without a dangling separator', () => {
    render(<ListSortMenu order={{ field: 'updated', direction: 'desc' }} onChange={vi.fn()} availableFields={['updated', 'created', 'title']} />);
    fireEvent.click(screen.getByRole('button', { name: 'Sorted by updated, latest first' }));
    expect(screen.queryByRole('menuitemradio', { name: 'Due' })).toBeNull();
    expect(screen.getAllByRole('menuitemradio')).toHaveLength(5);
    expect(screen.getAllByRole('separator')).toHaveLength(1);
  });

  it('works from the keyboard: arrows move through the radios and activating one reports it', () => {
    const onChange = vi.fn();
    render(<ListSortMenu order={{ field: 'updated', direction: 'desc' }} onChange={onChange} />);
    const trigger = screen.getByRole('button', { name: 'Sorted by updated, latest first' });
    fireEvent.click(trigger);
    const menu = screen.getByRole('menu', { name: 'Sort order' });
    expect(document.activeElement).toBe(screen.getByRole('menuitemradio', { name: 'Updated' }));
    fireEvent.keyDown(menu, { key: 'ArrowDown' });
    const created = screen.getByRole('menuitemradio', { name: 'Created' });
    expect(document.activeElement).toBe(created);
    // Items are native buttons, so Enter/Space activation is the browser's click; jsdom does not
    // synthesize it from a keydown, so the activation is dispatched as the click it becomes.
    fireEvent.click(created);
    expect(onChange).toHaveBeenCalledWith({ field: 'created', direction: 'desc' });
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it('still offers and checks the current field when it is not in availableFields', () => {
    render(<ListSortMenu order={{ field: 'due', direction: 'desc' }} onChange={vi.fn()} availableFields={['updated', 'created', 'title']} />);
    fireEvent.click(screen.getByRole('button', { name: 'Sorted by due, latest first' }));
    expect(screen.getByRole('menuitemradio', { name: 'Due' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.queryByRole('menuitemradio', { name: 'Scheduled' })).toBeNull();
  });
});
