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

describe('Sidebar desktop collapse controls', () => {
  beforeEach(() => {
    useStore.setState({
      view: 'unsorted',
      categories: [],
      unsortedCount: 0,
      hideSidebarBadges: false,
      diagnosticsIssueCount: 0,
      activeCategory: null,
      desktopSidebarCollapsed: false,
    });
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
  });

  it('fires the desktop collapse callback from the header control', () => {
    const onDesktopCollapse = vi.fn();

    render(
      <Sidebar
        onNewNote={vi.fn()}
        onImportImage={vi.fn()}
        onNewDrawing={vi.fn()}
        onSwitchBook={vi.fn()}
        onDesktopCollapse={onDesktopCollapse}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: /collapse navigation/i }));

    expect(onDesktopCollapse).toHaveBeenCalledTimes(1);
  });

  it('groups utility views under a Tools header, including a Trash item that routes to the trash view', () => {
    const setView = vi.fn();
    useStore.setState({ setView });

    render(
      <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={vi.fn()} />,
    );

    // Core surface and a Tools-group utility both render.
    expect(screen.getByRole('button', { name: /Book View/ })).toBeTruthy();
    expect(screen.getByText('Tools')).toBeTruthy();

    const trash = screen.getByRole('button', { name: /Trash/ });
    fireEvent.click(trash);
    expect(setView).toHaveBeenCalledWith('trash');
  });

  it('hides sidebar controls from assistive and pointer interaction when desktop-collapsed', () => {
    const { container } = render(
      <Sidebar
        onNewNote={vi.fn()}
        onImportImage={vi.fn()}
        onNewDrawing={vi.fn()}
        onSwitchBook={vi.fn()}
        isDesktopCollapsed
      />,
    );

    const sidebar = container.querySelector('aside');
    expect(sidebar?.getAttribute('aria-hidden')).toBe('true');
    expect(sidebar?.hasAttribute('inert')).toBe(true);
  });

  it('leaves hidden categories (resolved, ancestors included) out until "Show hidden" is pressed', () => {
    const listing = (name: string, hiddenInLists: boolean) => ({
      name, long_name: name, heading_level: 1, hidden_in_lists: hiddenInLists,
    });
    useStore.setState({
      categories: [listing('garden', false), listing('journal', true), listing('dreams', true)],
    });

    render(
      <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={vi.fn()} />,
    );

    expect(screen.getByRole('button', { name: /garden/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /dreams/ })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Show hidden (2)' }));
    expect(screen.getByRole('button', { name: /dreams/ })).toBeTruthy();
    expect(screen.getByRole('button', { name: /journal/ })).toBeTruthy();
  });
  it('labels every New-menu entry "New <type>" with an icon and shows the shortcut in the tooltip', () => {
    vi.spyOn(navigator, 'platform', 'get').mockReturnValue('MacIntel');
    const onNewNote = vi.fn();
    const onNewDrawing = vi.fn();
    render(
      <Sidebar onNewNote={onNewNote} onImportImage={vi.fn()} onNewDrawing={onNewDrawing} onSwitchBook={vi.fn()} />,
    );

    const newNoteButton = screen.getByRole('button', { name: 'New note' });
    expect(newNoteButton.getAttribute('title')).toBe('New note (⌘N)');

    fireEvent.click(screen.getByRole('button', { name: 'Create another type' }));
    const menuItems = Array.from(document.querySelectorAll('.sidebar-new-menu-item'));
    expect(menuItems.map((item) => item.querySelector('span:last-child')?.textContent)).toEqual([
      'New note', 'New quote', 'New reference', 'New to-do', 'New Q & A', 'New table', 'New code note',
      'New drawing', 'Import image…',
    ]);
    for (const item of menuItems) expect(item.querySelector('span[aria-hidden="true"]')).not.toBeNull();

    fireEvent.click(screen.getByRole('button', { name: /New quote/ }));
    expect(onNewNote).toHaveBeenCalledWith('note', 'quote');
    vi.restoreAllMocks();
  });
});
