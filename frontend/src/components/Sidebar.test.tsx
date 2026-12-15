import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Sidebar } from './Sidebar';
import { useStore } from '../lib/store';
import { installLocalStorageStub } from '../editor/editorTestFixtures';
import { SIDEBAR_TOOLS_COLLAPSED_STORAGE_KEY } from '../lib/sidebarToolsPreference';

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
      categoryNoteCounts: {},
    });
    // vitest's jsdom localStorage is unusable; the Tools-collapsed preference reads and writes it.
    installLocalStorageStub();
  });

  afterEach(() => {
    cleanup();
    vi.clearAllMocks();
    vi.unstubAllGlobals();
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

  it('says what the Notebox count counts, and says nothing while badges are hidden', () => {
    useStore.setState({ unsortedCount: 7 });
    render(<Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={vi.fn()} />);
    const notebox = screen.getByRole('button', { name: 'Notebox, 7 to place' });
    expect(notebox.title).toBe('7 to place in the book');
    expect(notebox.querySelector('.sidebar-badge')?.textContent).toBe('7 to place');

    act(() => useStore.setState({ hideSidebarBadges: true }));
    expect(screen.queryByRole('button', { name: /to place/ })).toBeNull();
    expect(document.querySelector('.sidebar-badge')).toBeNull();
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
    const menuItems = screen.getAllByRole('menuitem');
    expect(menuItems.map((item) => item.querySelector('.overflow-menu-item-label')?.textContent)).toEqual([
      'New note', 'New quote', 'New reference', 'New to-do', 'New Q & A', 'New table', 'New code note',
      'New drawing', 'Import image…',
    ]);
    for (const item of menuItems) expect(item.querySelector('span[aria-hidden="true"]')).not.toBeNull();

    fireEvent.click(screen.getByRole('menuitem', { name: /New quote/ }));
    expect(onNewNote).toHaveBeenCalledWith('note', 'quote');
    vi.restoreAllMocks();
  });

  it('nests child categories under their parent in book order, with accessible note counts', () => {
    const listing = (name: string, longName: string, parent: string | null, headingLevel = 1) => ({
      name, long_name: longName, heading_level: headingLevel, parent, hidden_in_lists: false,
    });
    useStore.setState({
      view: 'category',
      activeCategory: 'shade',
      categories: [
        listing('zebra', 'Zebra', null),
        listing('shade', 'Light and shade', 'house', 2),
        listing('attic', 'Attic', 'house', 3),
        listing('house', 'House', null),
        listing('constructor', 'Constructor', null),
      ],
      categoryNoteCounts: { house: 14, shade: 12, attic: 1, zebra: 0 },
    });
    render(
      <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={vi.fn()} />,
    );

    const rows = Array.from(document.querySelectorAll<HTMLButtonElement>('.sidebar-category-item'));
    expect(rows.map((row) => [row.dataset.depth, row.getAttribute('aria-label')])).toEqual([
      ['0', 'Constructor'],
      ['0', 'House, 14 notes'],
      ['1', 'Light and shade, 12 notes'],
      ['1', 'Attic, 1 note'],
      ['0', 'Zebra, 0 notes'],
    ]);
    // A name shared with an Object.prototype member gets no count rather than a function.
    expect(rows[0].querySelector('.sidebar-category-count')).toBeNull();
    expect(rows.map((row) => row.style.getPropertyValue('--sidebar-category-depth'))).toEqual(['0', '0', '1', '1', '0']);
    const active = screen.getByRole('button', { name: 'Light and shade, 12 notes' });
    expect(active.getAttribute('aria-current')).toBe('page');
    expect(active.querySelector('.sidebar-category-count')?.textContent).toBe('12');
    expect(screen.getByRole('button', { name: 'House, 14 notes' }).hasAttribute('aria-current')).toBe(false);
  });

  it('collapses the Tools group and remembers it across remounts', () => {
    useStore.setState({ diagnosticsIssueCount: 3 });
    const renderSidebar = () => render(
      <Sidebar onNewNote={vi.fn()} onImportImage={vi.fn()} onNewDrawing={vi.fn()} onSwitchBook={vi.fn()} />,
    );
    const first = renderSidebar();
    const toggle = screen.getByRole('button', { name: /Tools/ });
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    const toolsNav = document.getElementById(toggle.getAttribute('aria-controls')!);
    expect(toolsNav?.hidden).toBe(false);

    fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByRole('button', { name: /Trash/ })).toBeNull();
    expect(localStorage.getItem(SIDEBAR_TOOLS_COLLAPSED_STORAGE_KEY)).toBe('true');
    first.unmount();

    renderSidebar();
    const remountedToggle = screen.getByRole('button', { name: /Tools/ });
    expect(remountedToggle.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByRole('button', { name: /Trash/ })).toBeNull();
    // The collapsed header still carries the diagnostics badge.
    expect(remountedToggle.textContent).toContain('3');
    expect(remountedToggle.getAttribute('aria-label')).toBe('Tools, 3 diagnostics issues');

    fireEvent.click(remountedToggle);
    expect(screen.getByRole('button', { name: /Trash/ })).toBeTruthy();
    expect(localStorage.getItem(SIDEBAR_TOOLS_COLLAPSED_STORAGE_KEY)).toBe('false');
  });
});
