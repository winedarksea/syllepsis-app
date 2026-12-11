import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { PageHeader, PAGE_HEADER_OVERFLOW_BREAKPOINT_PX } from './PageHeader';
import type { OverflowMenuEntry } from './OverflowMenu';

const originalMatchMedia = window.matchMedia;

afterEach(() => {
  cleanup();
  window.matchMedia = originalMatchMedia;
});

/** Fakes a viewport width for max-width queries; returns a resize that fires change events. */
function fakeViewportWidth(initialWidthPx: number) {
  let widthPx = initialWidthPx;
  const listeners = new Set<() => void>();
  window.matchMedia = vi.fn((query: string) => {
    const maxWidthPx = Number(/max-width:\s*(\d+)px/.exec(query)?.[1] ?? Infinity);
    return {
      get matches() { return widthPx <= maxWidthPx; },
      media: query,
      addEventListener: (_type: string, listener: () => void) => listeners.add(listener),
      removeEventListener: (_type: string, listener: () => void) => listeners.delete(listener),
    };
  }) as unknown as typeof window.matchMedia;
  return (nextWidthPx: number) => {
    widthPx = nextWidthPx;
    act(() => listeners.forEach((listener) => listener()));
  };
}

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
