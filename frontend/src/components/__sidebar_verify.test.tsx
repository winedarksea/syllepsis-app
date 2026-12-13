import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Sidebar } from './Sidebar';
import { useStore } from '../lib/store';

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => vi.fn()),
}));

vi.mock('../lib/api', () => ({
  api: {
    cloudSyncProviderStatuses: vi.fn(async () => []),
    gitStatus: vi.fn(async () => ({ is_repository: false })),
    operationalActivitySummary: vi.fn(async () => ({})),
  },
}));

vi.mock('./Icon', () => ({
  Icon: ({ name }: { name: string }) => <span aria-hidden="true">{name}</span>,
}));

describe('verify header cleanup', () => {
  beforeEach(() => {
    useStore.setState({
      book: { name: 'Field Notes', path: '/books/field-notes', book_id: 'field-notes', open_warning: null },
      view: 'unsorted',
      categories: [],
      unsortedCount: 0,
      hideSidebarBadges: false,
      diagnosticsIssueCount: 0,
      activeCategory: null,
      desktopSidebarCollapsed: false,
    });
  });
  afterEach(() => { cleanup(); vi.clearAllMocks(); });

  it('shows the current book as a full-width switcher near the wordmark', () => {
    const onSwitchBook = vi.fn();
    render(
      <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={onSwitchBook} />,
    );

    expect(screen.getByText('Syllepsis').tagName).toBe('SPAN');
    // The book name is itself the full-width switcher, named for both its action and the book.
    const switcher = screen.getByRole('button', { name: 'Switch book (open: Field Notes)' });
    expect(switcher.textContent).toContain('Field Notes');
    fireEvent.click(switcher);
    expect(onSwitchBook).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: 'Settings' })).toBeTruthy();
    expect(screen.getByRole('button', { name: /collapse navigation/i })).toBeTruthy();
  });

  it('disables the switcher and says so while the open note saves before a switch', () => {
    const onSwitchBook = vi.fn();
    render(
      <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={onSwitchBook} switchingBook />,
    );

    const switcher = screen.getByRole<HTMLButtonElement>('button', { name: 'Saving before switching from Field Notes' });
    expect(switcher.disabled).toBe(true);
    expect(switcher.textContent).toContain('Saving…');
  });
});
