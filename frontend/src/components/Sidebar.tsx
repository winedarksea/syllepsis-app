import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { useStore, type View } from '../lib/store';
import { VIEW_LABELS } from '../lib/viewLabels';
import { APP_SHORTCUTS, labelWithShortcut } from '../lib/appShortcuts';
import { api } from '../lib/api';
import {
  cloudSyncFinishedIsForOpenBook,
  describeSyncPassFailure,
  routeSyncPassRejection,
} from '../lib/massDeletionRefusalStore';
import type { CategoryListing, ClassificationKind, CloudSyncFinished, ObjectType } from '../types';
import type { SignatureSlot } from '../theme/themes';
import { Icon } from './Icon';
import { SidebarCategoryTree } from './SidebarCategoryTree';
import { readSidebarToolsCollapsed, writeSidebarToolsCollapsed } from '../lib/sidebarToolsPreference';
import { describeError } from '../lib/describeError';
import { showToast, type ToastKind } from '../lib/toastStore';
import './Sidebar.css';

interface Props {
  onNewNote: (type?: ObjectType, classification?: ClassificationKind) => void;
  onImportImage: () => void;
  onNewDrawing: () => void;
  onSwitchBook: () => void;
  switchingBook?: boolean;
  isMobileOpen?: boolean;
  onClose?: () => void;
  isDesktopCollapsed?: boolean;
  onDesktopCollapse?: () => void;
}

// Object types a user can create directly from the New menu. (Commentary is produced by AI tools.)
// Every entry reads "New <type>" in sentence case, with an icon.
const NEW_TYPES: { type: ObjectType; classification?: ClassificationKind; label: string; icon: string }[] = [
  { type: 'note', classification: 'note', label: 'New note', icon: 'edit_note' },
  { type: 'note', classification: 'quote', label: 'New quote', icon: 'format_quote' },
  { type: 'note', classification: 'reference', label: 'New reference', icon: 'bookmark' },
  { type: 'note', classification: 'todo', label: 'New to-do', icon: 'checklist' },
  { type: 'note', classification: 'qa', label: 'New Q & A', icon: 'help' },
  { type: 'table', label: 'New table', icon: 'table' },
  { type: 'note', classification: 'code', label: 'New code note', icon: 'code' },
];

type NavItem = { view: View; icon: string; slot?: SignatureSlot };

// Core surfaces for reading and organizing the book. Labels come from VIEW_LABELS.
const CORE_NAV: NavItem[] = [
  { view: 'book', icon: 'menu_book', slot: 'book' },
  { view: 'unsorted', icon: 'inbox', slot: 'unsorted' },
  { view: 'tasks', icon: 'task_alt' },
  { view: 'search', icon: 'search', slot: 'search' },
  { view: 'graph', icon: 'hub', slot: 'graph' },
  { view: 'worlds', icon: 'map', slot: 'worlds' },
];

// Utility views, grouped under a "Tools" header.
const TOOLS_NAV: NavItem[] = [
  { view: 'packs', icon: 'inventory_2', slot: 'packs' },
  { view: 'text_import', icon: 'upload_file' },
  { view: 'style_cards', icon: 'style' },
  { view: 'stats', icon: 'bar_chart' },
  { view: 'diagnostics', icon: 'monitor_heart' },
  { view: 'duplicate_review', icon: 'compare' },
  { view: 'trash', icon: 'delete' },
];

export function Sidebar({
  onNewNote,
  onImportImage,
  onNewDrawing,
  onSwitchBook,
  switchingBook = false,
  isMobileOpen = false,
  onClose,
  isDesktopCollapsed = false,
  onDesktopCollapse,
}: Props) {
  const { book, view, setView, categories, categoryNoteCounts, unsortedCount, hideSidebarBadges, diagnosticsIssueCount, activeCategory, setActiveCategory } = useStore();
  const [newMenuOpen, setNewMenuOpen] = useState(false);
  const [toolsCollapsed, setToolsCollapsed] = useState(readSidebarToolsCollapsed);
  const toolsNavId = useId();
  const toggleToolsCollapsed = useCallback(() => {
    const nextToolsCollapsed = !toolsCollapsed;
    setToolsCollapsed(nextToolsCollapsed);
    writeSidebarToolsCollapsed(nextToolsCollapsed);
  }, [toolsCollapsed]);
  // Collapsing must not hide that diagnostics found problems.
  const showCollapsedToolsDiagnosticsBadge = toolsCollapsed && diagnosticsIssueCount > 0 && !hideSidebarBadges;

  type SyncMode = 'cloud' | 'git' | 'local';
  const [syncMode, setSyncMode] = useState<SyncMode>('local');
  const [activeProvider, setActiveProvider] = useState<string | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [syncMsg, setSyncMsg] = useState<string | null>(null);
  const syncMsgTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // The tooltip serves desktop hover; the toast is what phones (no hover) actually see.
  const showSyncMsg = useCallback((msg: string, kind: ToastKind = 'info', detail?: string) => {
    showToast({ message: msg, kind, detail });
    setSyncMsg(msg);
    if (syncMsgTimer.current) clearTimeout(syncMsgTimer.current);
    syncMsgTimer.current = setTimeout(() => setSyncMsg(null), 3000);
  }, []);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const statuses = await api.cloudSyncProviderStatuses();
        const active = statuses.find((s) => s.active_for_current_book && s.connected);
        if (!cancelled) {
          if (active) {
            setSyncMode('cloud');
            setActiveProvider(active.provider);
            return;
          }
        }
        const git = await api.gitStatus();
        if (!cancelled) {
          setSyncMode(git.is_repository ? 'git' : 'local');
        }
      } catch {
        // silently keep 'local' default
      }
    })();
    return () => { cancelled = true; };
  }, []);

  useEffect(() => {
    if (syncMode !== 'cloud' || !activeProvider) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    listen<CloudSyncFinished>('cloud-sync-finished', (event) => {
      if (!cloudSyncFinishedIsForOpenBook(event.payload)) return;
      const { provider, report, error, mass_deletion_refusal } = event.payload;
      if (provider !== activeProvider) return;
      setSyncing(false);
      if (mass_deletion_refusal) {
        // The mass-deletion dialog carries the detail and the choice; nothing was synced.
        showSyncMsg('Sync paused until you confirm the deletions');
      } else if (error) {
        const { summary, detail } = describeError(error);
        showSyncMsg(`Sync error: ${summary}`, 'error', detail);
      } else if (report) {
        const total = report.pushed.length + report.pulled.length + report.merged.length;
        showSyncMsg(total > 0 ? `Synced (${total} changes)` : 'Up to date', 'success');
      }
    }).then((fn) => {
      if (disposed) { fn(); return; }
      unlisten = fn;
    }).catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [syncMode, activeProvider, showSyncMsg]);

  const handleSync = useCallback(async () => {
    if (syncing) return;
    setSyncing(true);
    const bookPathAtStart = useStore.getState().book?.path ?? null;
    try {
      if (syncMode === 'cloud' && activeProvider) {
        await api.syncManagedCloudNow(activeProvider);
        // result arrives via cloud-sync-finished listener; setSyncing(false) handled there
      } else if (syncMode === 'git') {
        await api.gitPull();
        setSyncing(false);
        showSyncMsg('Git pull complete', 'success');
      } else {
        await api.operationalActivitySummary();
        setSyncing(false);
        showSyncMsg('Refreshed');
      }
    } catch (e) {
      setSyncing(false);
      if (syncMode === 'cloud' && activeProvider && routeSyncPassRejection(e, { kind: 'cloud', provider: activeProvider }, bookPathAtStart)) return;
      const { summary, detail } = describeError(describeSyncPassFailure(e));
      showSyncMsg(summary, 'error', detail);
    }
  }, [syncing, syncMode, activeProvider, showSyncMsg]);

  const closeMobileDrawer = useCallback(() => {
    setNewMenuOpen(false);
    onClose?.();
  }, [onClose]);

  const handleView = useCallback((nextView: View) => {
    setView(nextView);
    closeMobileDrawer();
  }, [closeMobileDrawer, setView]);

  const handleCategory = useCallback((cat: CategoryListing) => {
    setActiveCategory(cat.name);
    setView('category');
    closeMobileDrawer();
  }, [closeMobileDrawer, setActiveCategory, setView]);

  const createType = useCallback((type: ObjectType, classification?: ClassificationKind) => {
    setNewMenuOpen(false);
    onNewNote(type, classification);
    onClose?.();
  }, [onClose, onNewNote]);

  const handleNewNote = useCallback(() => {
    onNewNote('note', 'note');
    closeMobileDrawer();
  }, [closeMobileDrawer, onNewNote]);

  const handleImportImage = useCallback(() => {
    setNewMenuOpen(false);
    onImportImage();
    onClose?.();
  }, [onClose, onImportImage]);

  const handleNewDrawing = useCallback(() => {
    setNewMenuOpen(false);
    onNewDrawing();
    onClose?.();
  }, [onClose, onNewDrawing]);

  const renderNavItem = (item: NavItem) => (
    <button
      key={item.view}
      type="button"
      className={`sidebar-item ${view === item.view ? 'active' : ''}`}
      aria-current={view === item.view ? 'page' : undefined}
      onClick={() => handleView(item.view)}
    >
      <Icon name={item.icon} slot={item.slot} className="sidebar-item-icon" size={19} />
      <span>{VIEW_LABELS[item.view]}</span>
      {item.view === 'unsorted' && unsortedCount > 0 && !hideSidebarBadges && (
        <span className="sidebar-badge">{unsortedCount}</span>
      )}
      {item.view === 'diagnostics' && diagnosticsIssueCount > 0 && !hideSidebarBadges && (
        <span className="sidebar-badge sidebar-badge--diag">{diagnosticsIssueCount}</span>
      )}
    </button>
  );

  const syncButtonLabel = syncMsg ?? (syncing
    ? 'Syncing...'
    : syncMode === 'cloud'
      ? 'Sync to cloud now'
      : syncMode === 'git'
        ? 'Pull latest changes from Git'
        : 'Refresh sync status');

  return (
    <aside
      className={`sidebar ${isMobileOpen ? 'mobile-open' : ''}`}
      aria-label="Workspace navigation"
      aria-hidden={isDesktopCollapsed}
      inert={isDesktopCollapsed ? true : undefined}
    >
      <div className="sidebar-header">
        <span className="sidebar-app-name">Syllepsis</span>
        <div className="sidebar-header-actions">
          <button
            className={`sidebar-theme-btn ${view === 'settings' ? 'active' : ''}`}
            onClick={() => handleView('settings')}
            title="Settings"
          >
            <Icon name="settings" size={18} />
          </button>
          <button
            className="sidebar-theme-btn sidebar-desktop-collapse"
            onClick={onDesktopCollapse}
            title="Collapse navigation"
            aria-label="Collapse navigation"
          >
            <Icon name="left_panel_close" size={18} />
          </button>
          <button
            className="sidebar-theme-btn sidebar-mobile-close"
            onClick={closeMobileDrawer}
            title="Close navigation"
            aria-label="Close navigation"
          >
            <Icon name="close" size={18} />
          </button>
        </div>
      </div>

      {book && (
        <div className="sidebar-book">
          <span className="sidebar-book-name" title={book.name}>{book.name}</span>
          <button
            type="button"
            className="sidebar-switch-book"
            onClick={onSwitchBook}
            disabled={switchingBook}
          >
            <Icon name="swap_horiz" size={18} />
            {switchingBook ? 'Saving…' : 'Switch book'}
          </button>
        </div>
      )}

      {/* Phone drawer: only this region scrolls, so the footer's New Note stays pinned in view. */}
      <div className="sidebar-scroll-region">
        <nav className="sidebar-nav">
          {CORE_NAV.map(renderNavItem)}
        </nav>

        <button
          type="button"
          className="sidebar-section-header sidebar-section-toggle"
          aria-expanded={!toolsCollapsed}
          aria-controls={toolsNavId}
          onClick={toggleToolsCollapsed}
          aria-label={showCollapsedToolsDiagnosticsBadge ? `Tools, ${diagnosticsIssueCount} diagnostics issues` : undefined}
        >
          <Icon name={toolsCollapsed ? 'chevron_right' : 'expand_more'} size={16} />
          <span>Tools</span>
          {showCollapsedToolsDiagnosticsBadge && (
            <span className="sidebar-badge sidebar-badge--diag" aria-hidden="true">
              {diagnosticsIssueCount}
            </span>
          )}
        </button>
        <nav className="sidebar-nav" id={toolsNavId} aria-label="Tools" hidden={toolsCollapsed}>
          {TOOLS_NAV.map(renderNavItem)}
        </nav>

        <div className="sidebar-section-header">Categories</div>
        <SidebarCategoryTree
          categories={categories}
          categoryNoteCounts={categoryNoteCounts}
          activeCategoryName={view === 'category' ? activeCategory : null}
          onSelectCategory={handleCategory}
        />
      </div>

      <div className="sidebar-footer">
        <div className="sidebar-new-group">
          <button
            className="sidebar-new-note"
            onClick={handleNewNote}
            title={labelWithShortcut('New note', APP_SHORTCUTS.newNote.id)}
          >
            <Icon name="add" slot="new" size={18} />
            <span>New note</span>
          </button>
          <button
            className="sidebar-new-caret"
            onClick={() => setNewMenuOpen((v) => !v)}
            title="Create another type"
            aria-label="Create another type"
          >
            <Icon name="expand_more" size={18} />
          </button>
          {newMenuOpen && (
            <div className="sidebar-new-menu">
              {NEW_TYPES.map((t) => (
                <button key={`${t.type}-${t.classification ?? 'storage'}`} className="sidebar-new-menu-item" onClick={() => createType(t.type, t.classification)}>
                  <Icon name={t.icon} size={18} />
                  <span>{t.label}</span>
                </button>
              ))}
              <button className="sidebar-new-menu-item" onClick={handleNewDrawing}>
                <Icon name="draw" size={18} />
                <span>New drawing</span>
              </button>
              <button className="sidebar-new-menu-item" onClick={handleImportImage}>
                <Icon name="image" size={18} />
                <span>Import image…</span>
              </button>
            </div>
          )}
        </div>
        <button
          className={`sidebar-sync-btn${syncing ? ' sidebar-sync-btn--busy' : ''}`}
          onClick={handleSync}
          title={syncButtonLabel}
          aria-label={syncButtonLabel}
          data-tooltip={syncButtonLabel}
          disabled={syncing}
        >
          <Icon
            name={syncMode === 'cloud' ? 'cloud_sync' : syncMode === 'git' ? 'merge' : 'cloud_off'}
            slot={syncMode === 'cloud' ? 'sync' : syncMode === 'git' ? 'sync_git' : 'sync_off'}
            size={18}
          />
        </button>
      </div>
    </aside>
  );
}
