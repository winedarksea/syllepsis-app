import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { PageHeader, PAGE_HEADER_OVERFLOW_BREAKPOINT_PX } from './PageHeader';
import type { OverflowMenuEntry } from './OverflowMenu';
import { fakeViewportWidth } from '../test/fakeViewportWidth';
import { useStore } from '../lib/store';
import { PAGE_HEADER_SEARCH_BUTTON_LABEL } from './PageHeaderSearchButton';

const originalMatchMedia = window.matchMedia;

afterEach(() => {
  cleanup();
  window.matchMedia = originalMatchMedia;
});

function renderHeaderWithActions() {
  const onExport = vi.fn();
  const onDelete = vi.fn();
  const actions: OverflowMenuEntry[] = [
    { key: 'export', label: 'Export', onSelect: onExport },
    { type: 'separator', key: 'divider' },
    { key: 'delete', label: 'Delete', onSelect: onDelete, danger: true, disabled: true, title: 'Only empty' },
  ];
  render(
    <PageHeader title="Book" overflowActions={actions}>
      <button type="button">Contents</button>
    </PageHeader>,
  );
  return { onExport, onDelete };
}

describe('PageHeader overflowActions', () => {
  it('renders actions as inline buttons above the phone breakpoint', () => {
    fakeViewportWidth(PAGE_HEADER_OVERFLOW_BREAKPOINT_PX + 1);
    const { onExport } = renderHeaderWithActions();

    expect(screen.queryByRole('button', { name: 'More actions' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Export' }));
    expect(onExport).toHaveBeenCalledTimes(1);
    const deleteButton = screen.getByRole('button', { name: 'Delete' }) as HTMLButtonElement;
    expect(deleteButton.disabled).toBe(true);
    expect(deleteButton.title).toBe('Only empty');
    expect(deleteButton.className).toContain('btn--danger');
    expect(screen.getByRole('button', { name: 'Contents' })).toBeTruthy();
  });

  it('collapses actions into a menu at the phone breakpoint, keeping children visible', () => {
    fakeViewportWidth(PAGE_HEADER_OVERFLOW_BREAKPOINT_PX);
    const { onExport } = renderHeaderWithActions();

    expect(screen.queryByRole('button', { name: 'Export' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Contents' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    expect(screen.getAllByRole('separator')).toHaveLength(1);
    fireEvent.click(screen.getByRole('menuitem', { name: 'Export' }));
    expect(onExport).toHaveBeenCalledTimes(1);
  });

  it('switches between inline and menu when the viewport crosses the breakpoint', () => {
    const resizeViewport = fakeViewportWidth(1000);
    renderHeaderWithActions();
    expect(screen.getByRole('button', { name: 'Export' })).toBeTruthy();

    resizeViewport(360);
    expect(screen.queryByRole('button', { name: 'Export' })).toBeNull();
    expect(screen.getByRole('button', { name: 'More actions' })).toBeTruthy();
  });

  it('renders inline when matchMedia is unavailable', () => {
    window.matchMedia = undefined as unknown as typeof window.matchMedia;
    renderHeaderWithActions();
    expect(screen.getByRole('button', { name: 'Export' })).toBeTruthy();
  });
});

describe('PageHeader shell', () => {
  afterEach(() => useStore.setState({ view: 'unsorted' }));

  it('offers Search in the header, so a phone reaches it without the drawer', () => {
    useStore.setState({ view: 'unsorted' });
    render(<PageHeader title="Notebox" />);
    fireEvent.click(screen.getByRole('button', { name: PAGE_HEADER_SEARCH_BUTTON_LABEL }));
    expect(useStore.getState().view).toBe('search');
  });

  it('leaves the Search shortcut out on Search itself', () => {
    useStore.setState({ view: 'search' });
    render(<PageHeader title="Search" />);
    expect(screen.queryByRole('button', { name: PAGE_HEADER_SEARCH_BUTTON_LABEL })).toBeNull();
  });

  it('lines list-view headers up with the list column on request', () => {
    const { container, rerender } = render(<PageHeader title="Notebox" alignToListColumn />);
    expect(container.querySelector('header')?.classList.contains('page-header--list-column')).toBe(true);
    rerender(<PageHeader title="Book" />);
    expect(container.querySelector('header')?.classList.contains('page-header--list-column')).toBe(false);
  });
});
