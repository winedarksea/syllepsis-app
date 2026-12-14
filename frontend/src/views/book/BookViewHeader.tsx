// Book View's header. Wide screens keep the tools on the title row, with Contents in the side
// column. Narrow shells (sidebar collapsed) let the book title lead: title and Search on row one;
// Contents, Arrange and the More menu on a quiet second row. Arrange and the Completion log
// replace the reading controls with Done on the title row. More stays a menu across the whole
// narrow range, so a wider phone never wraps a row of inline exports.

import type { ReactNode } from 'react';
import { Icon } from '../../components/Icon';
import { OverflowMenu, type OverflowMenuEntry } from '../../components/OverflowMenu';
import { PageHeader, PAGE_HEADER_NARROW_SHELL_QUERY } from '../../components/PageHeader';
import { useMediaQuery } from '../../lib/useMediaQuery';

const READING_TOOL_ICON_SIZE = 20;
const DISCLOSURE_ICON_SIZE = 18;

interface BookViewHeaderProps {
  title: string;
  icon?: ReactNode;
  /** Reading the book; otherwise Arrange or the Completion log owns the header. */
  reading: boolean;
  /** The book has headings, so Contents has something to list. */
  hasContents: boolean;
  contentsOpen: boolean;
  onToggleContents: () => void;
  onArrange: () => void;
  onDone: () => void;
  /** Exports, Publish and Completion log. */
  actions: OverflowMenuEntry[];
}

export function BookViewHeader({
  title, icon, reading, hasContents, contentsOpen, onToggleContents, onArrange, onDone, actions,
}: BookViewHeaderProps) {
  const narrowShell = useMediaQuery(PAGE_HEADER_NARROW_SHELL_QUERY);
  const contentsButton = reading && hasContents && (
    <button
      type="button"
      className="btn btn--ghost bv-toc-toggle"
      onClick={onToggleContents}
      aria-expanded={contentsOpen}
    >
      <Icon name="toc" size={READING_TOOL_ICON_SIZE} className="bv-toc-toggle-icon" />
      Contents
      <Icon name={contentsOpen ? 'expand_less' : 'expand_more'} size={DISCLOSURE_ICON_SIZE} />
    </button>
  );
  const doneButton = <button type="button" className="btn btn--ghost bv-header-done" onClick={onDone}>Done</button>;

  if (!narrowShell) {
    return (
      <PageHeader title={title} icon={icon} overflowActions={actions}>
        {contentsButton}
        {reading ? <button type="button" className="btn" onClick={onArrange}>Arrange</button> : doneButton}
      </PageHeader>
    );
  }

  const moreMenu = (
    <OverflowMenu
      items={actions}
      triggerAriaLabel="More actions"
      triggerTitle="More actions"
      triggerClassName="btn btn--ghost btn--icon page-header-overflow-trigger"
      menuAriaLabel="Page actions"
    />
  );
  if (!reading) {
    return (
      <PageHeader title={title} icon={icon} toolsBesideTitle>
        {doneButton}
        {moreMenu}
      </PageHeader>
    );
  }
  return (
    <PageHeader
      title={title}
      icon={icon}
      secondary={(
        <div className="bv-reading-tools">
          {contentsButton}
          <button type="button" className="btn btn--ghost bv-arrange-button" onClick={onArrange}>
            <Icon name="swap_vert" size={READING_TOOL_ICON_SIZE} className="bv-arrange-icon" />
            Arrange
          </button>
          <span className="bv-reading-tools-spacer" />
          {moreMenu}
        </div>
      )}
    />
  );
}
