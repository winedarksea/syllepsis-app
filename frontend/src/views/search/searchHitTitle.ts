import { displayTitle, UNTITLED_DISPLAY_TITLE } from '../../lib/utils';
import type { SearchHit } from '../../types';

/** A hit's row title: its own title, else its first body line (BE-2), else its summary. */
export function searchHitTitle(hit: Pick<SearchHit, 'title' | 'first_line' | 'summary'>): string {
  const titleOrFirstLine = displayTitle(hit.title, undefined, hit.first_line);
  if (titleOrFirstLine !== UNTITLED_DISPLAY_TITLE) return titleOrFirstLine;
  return displayTitle(hit.title, hit.summary);
}
