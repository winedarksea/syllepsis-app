// Shared topbar for app views. Lays out three competing elements consistently across screen
// sizes: an in-flow sidebar-menu button (narrow shells only), the page title, and the page's
// tools/filters. On narrow shells the tools wrap to a second row beneath the menu+title so the
// floating overlay toggle never has to cover the header, unless the view keeps them beside the
// title (toolsBesideTitle). Secondary actions passed as overflowActions sit inline on wide screens
// and collapse into a "More" menu on phones, which keeps the title row to a single line there.
// Phones get two fixed rows: a 56px title row and a 48px action row (`secondary`).

import type { ReactNode } from 'react';
import { Icon } from './Icon';
import { OverflowMenu, type OverflowMenuEntry } from './OverflowMenu';
import { PageHeaderSearchButton } from './PageHeaderSearchButton';
import { useStore } from '../lib/store';
import { useMediaQuery } from '../lib/useMediaQuery';
import './PageHeader.css';

/** In-flow sidebar toggle. Hidden on desktop (persistent sidebar); shown on narrow shells.
 *  Exported so views with bespoke toolbars (e.g. Graph) can place it without a full PageHeader. */
export function SidebarMenuButton() {
  const setSidebarOpen = useStore((s) => s.setSidebarOpen);
  const sidebarOpen = useStore((s) => s.sidebarOpen);
  return (
    <button
      className="btn btn--ghost btn--icon page-header-menu"
      type="button"
      onClick={() => setSidebarOpen(true)}
      aria-label="Open navigation"
      aria-expanded={sidebarOpen}
    >
      <Icon name="menu" size={22} />
    </button>
  );
}

interface PageHeaderProps {
  /** Page name; rendered left of the tools. Omit for views where tools are the header. */
  title?: ReactNode;
  /** Optional leading glyph/badge shown before the title. */
  icon?: ReactNode;
  /** Tools, filters, and actions for this page. */
  children?: ReactNode;
  /** Optional second row: tabs, sub-toolbars, or metadata. */
  secondary?: ReactNode;
  /** Secondary actions: inline buttons above the phone breakpoint, a "More" menu at or below it.
   *  Separators only show in the menu. */
  overflowActions?: OverflowMenuEntry[];
  /** List views: line the title and tools up with the bounded list column (.list-row-column)
   *  below, instead of the page edge. */
  alignToListColumn?: boolean;
  /** Keep `children` on the title row on narrow shells instead of a row of their own. Implied by
   *  overflowActions. Use when the tools are a few compact buttons. */
  toolsBesideTitle?: boolean;
  /** A view switcher (e.g. Tasks' Board/List menu) placed right after the title, before Search. */
  viewMenu?: ReactNode;
  /** False hides the narrow-shell Search shortcut (e.g. while a selection owns the header). */
  showSearch?: boolean;
}

/** At or below this width overflowActions collapse into a menu. Matches the phone breakpoint
 *  (max-width: 640px) used across the view stylesheets. */
export const PAGE_HEADER_OVERFLOW_BREAKPOINT_PX = 640;
export const PAGE_HEADER_OVERFLOW_QUERY = `(max-width: ${PAGE_HEADER_OVERFLOW_BREAKPOINT_PX}px)`;
/** Narrow shell: the sidebar collapses into a drawer and the header shows Menu and Search (the
 *  900px breakpoint in PageHeader.css and App.css). */
export const PAGE_HEADER_NARROW_SHELL_QUERY = '(max-width: 900px)';
const INLINE_ACTION_ICON_SIZE = 16;

function PageHeaderOverflowActions({ actions }: { actions: OverflowMenuEntry[] }) {
  const collapsed = useMediaQuery(PAGE_HEADER_OVERFLOW_QUERY);
  if (collapsed) {
    return (
      <OverflowMenu
        items={actions}
        triggerAriaLabel="More actions"
        triggerTitle="More actions"
        triggerClassName="btn btn--ghost btn--icon page-header-overflow-trigger"
        menuAriaLabel="Page actions"
      />
    );
  }
  return (
    <>
      {actions.map((action) => action.type === 'separator' ? null : (
        <button
          key={action.key}
          type="button"
          className={`btn${action.danger ? ' btn--danger' : ''}`}
          onClick={action.onSelect}
          disabled={action.disabled}
          title={action.title}
          aria-controls={action.ariaControls}
          aria-expanded={action.ariaExpanded}
        >
          {action.icon && <Icon name={action.icon} size={INLINE_ACTION_ICON_SIZE} />}
          {action.label}
          {action.trailing}
        </button>
      ))}
    </>
  );
}

export function PageHeader({
  title, icon, children, secondary, overflowActions, alignToListColumn = false, toolsBesideTitle = false, viewMenu,
  showSearch = true,
}: PageHeaderProps) {
  const hasTitle = icon != null || title != null;
  const hasOverflowActions = overflowActions != null && overflowActions.length > 0;
  const hasTools = children != null || hasOverflowActions;
  return (
    <header
      className={[
        'page-header',
        hasOverflowActions || toolsBesideTitle ? 'page-header--tools-beside-title' : '',
        alignToListColumn ? 'page-header--list-column' : '',
      ].filter(Boolean).join(' ')}
    >
      <div className="page-header-bar">
        <SidebarMenuButton />
        {hasTitle && (
          <h2 className="page-header-title">
            {icon}
            <span className="page-header-title-text">{title}</span>
          </h2>
        )}
        {viewMenu != null && <div className="page-header-view-menu">{viewMenu}</div>}
        {showSearch && <PageHeaderSearchButton />}
        {hasTools && (
          <div className="page-header-tools">
            {children}
            {hasOverflowActions && <PageHeaderOverflowActions actions={overflowActions} />}
          </div>
        )}
      </div>
      {secondary != null && <div className="page-header-secondary">{secondary}</div>}
    </header>
  );
}
