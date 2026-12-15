// The badge an imported source's notes carry ("Chen et al. · PDF · p. 12"). It is a button of its
// own (never inside a row's open button): pressing it lists everything from that source in the
// Notebox (Recent, filtered to the source), so a paper stays one identifiable source however many
// notes it became.

import { showNotesFromSource } from '../views/notebox/noteboxSourceFilterRequest';
import { sourceBadgeLabel, sourceBadgeLabelAfterTitle, sourceTitleLabel } from '../lib/noteSource';
import type { SourceOrigin } from '../types';
import { Icon } from './Icon';
import './SourceBadge.css';

const SOURCE_BADGE_ICON_SIZE_PX = 14;

interface SourceBadgeProps {
  source: SourceOrigin;
  className?: string;
  /** False keeps it out of the Tab order (a list with roving focus, like Search's). */
  tabbable?: boolean;
}

export function SourceBadge({ source, className, tabbable = true }: SourceBadgeProps) {
  const label = sourceBadgeLabel(source);
  return (
    <button
      type="button"
      className={`source-badge${className ? ` ${className}` : ''}`}
      tabIndex={tabbable ? undefined : -1}
      aria-label={`Source: ${label}. Show every note from ${sourceTitleLabel(source)}`}
      title={`Show every note from ${sourceTitleLabel(source)}`}
      onClick={() => showNotesFromSource(source)}
    >
      <Icon name="format_quote" size={SOURCE_BADGE_ICON_SIZE_PX} />
      {/* Two parts, so a long title is cut short before the page is. */}
      <span className="source-badge__label">
        <span className="source-badge__title">{sourceTitleLabel(source)}</span>
        <span className="source-badge__pages">{sourceBadgeLabelAfterTitle(source)}</span>
      </span>
    </button>
  );
}
