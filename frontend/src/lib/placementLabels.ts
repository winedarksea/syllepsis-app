// Display text for placement suggestions.

import { displayTitle } from './utils';
import type { PlacementAnchor } from '../types/placement';

/** The anchor's title (or first line when untitled), then its chapter path. */
export function anchorLabel(anchor: PlacementAnchor): string {
  const label = displayTitle(anchor.title, anchor.summary, anchor.body_first_line);
  return anchor.chapter_path.length ? `${label} · ${anchor.chapter_path.join(' › ')}` : label;
}
