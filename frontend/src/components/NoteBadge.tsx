// Notebox badges (Orphan, Dusty, Evergreen): a short label on the card, with a tooltip that says
// why the note earned it. Thresholds come from the book's `notebox_badges` config.
import type { NoteboxBadge, NoteboxBadgesConfig } from '../types';
import './NoteBadge.css';

type BadgeThresholds = Pick<NoteboxBadgesConfig, 'dusty_after_days' | 'evergreen_min_opens' | 'evergreen_window_days'>;

const BADGE_LABELS: Record<NoteboxBadge, string> = {
  Orphan: 'Orphan',
  Dusty: 'Dusty',
  Evergreen: 'Evergreen',
};

function noteBadgeExplanation(badge: NoteboxBadge, thresholds: BadgeThresholds): string {
  switch (badge) {
    case 'Orphan':
      return 'No other note links here, and it has no category.';
    case 'Dusty':
      return `Not edited, or opened on this device, for more than ${thresholds.dusty_after_days} days.`;
    case 'Evergreen':
      return `Opened at least ${thresholds.evergreen_min_opens} times on this device in the last `
        + `${thresholds.evergreen_window_days} days.`;
  }
}

export function NoteBadge({ badge, thresholds }: { badge: NoteboxBadge; thresholds: BadgeThresholds }) {
  return (
    <span
      className={`note-badge note-badge-${badge.toLowerCase()}`}
      title={noteBadgeExplanation(badge, thresholds)}
    >
      {BADGE_LABELS[badge]}
    </span>
  );
}
