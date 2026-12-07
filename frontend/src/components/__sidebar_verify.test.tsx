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
      hideUnsortedBadge: false,
      diagnosticsIssueCount: 0,
      activeCategory: null,
      desktopSidebarCollapsed: false,
    });
  });
  afterEach(() => { cleanup(); vi.clearAllMocks(); });

  it('shows the current book and a visible switch action near the wordmark', () => {
    const onSwitchBook = vi.fn();
    render(
      <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={onSwitchBook} />,
    );

    expect(screen.getByText('Syllepsis').tagName).toBe('SPAN');
    expect(screen.getByText('Field Notes')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Switch book' }));
    expect(onSwitchBook).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: 'Settings' })).toBeTruthy();
    expect(screen.getByRole('button', { name: /collapse navigation/i })).toBeTruthy();
  });
});
