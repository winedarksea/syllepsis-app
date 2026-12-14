import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { fakeViewportWidth } from '../../test/fakeViewportWidth';
import { BookViewHeader } from './BookViewHeader';

const originalMatchMedia = window.matchMedia;

afterEach(() => {
  cleanup();
  window.matchMedia = originalMatchMedia;
});

// A wider phone or small tablet: the sidebar is collapsed but the page is past the phone breakpoint.
const NARROW_SHELL_WIDTH_PX = 800;

function renderHeader(overrides: Partial<Parameters<typeof BookViewHeader>[0]> = {}) {
  const props = {
    title: 'Stress Book',
    reading: true,
    hasContents: true,
    contentsOpen: false,
    onToggleContents: vi.fn(),
    onArrange: vi.fn(),
    onDone: vi.fn(),
    actions: [{ key: 'export-markdown', label: 'Export Markdown', onSelect: vi.fn() }],
    ...overrides,
  };
  render(<BookViewHeader {...props} />);
  return props;
}

describe('BookViewHeader on a narrow shell', () => {
  it('puts Contents, Arrange and More on the second row, keeping exports in More', () => {
    fakeViewportWidth(NARROW_SHELL_WIDTH_PX);
    const props = renderHeader();
    const secondRow = within(document.querySelector('.page-header-secondary') as HTMLElement);
    const contents = secondRow.getByRole('button', { name: 'Contents' });
    expect(contents.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(secondRow.getByRole('button', { name: 'Arrange' }));
    expect(props.onArrange).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: 'Export Markdown' })).toBeNull();
    fireEvent.click(secondRow.getByRole('button', { name: 'More actions' }));
    expect(screen.getByRole('menuitem', { name: 'Export Markdown' })).toBeTruthy();
  });

  it('omits Contents when the book has no headings', () => {
    fakeViewportWidth(NARROW_SHELL_WIDTH_PX);
    renderHeader({ hasContents: false });
    expect(screen.queryByRole('button', { name: 'Contents' })).toBeNull();
  });

  it('replaces the reading controls with Done on the title row while arranging', () => {
    fakeViewportWidth(NARROW_SHELL_WIDTH_PX);
    const props = renderHeader({ reading: false, title: 'Arrange' });
    expect(document.querySelector('.page-header-secondary')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Arrange' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(props.onDone).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: 'More actions' })).toBeTruthy();
  });
});
