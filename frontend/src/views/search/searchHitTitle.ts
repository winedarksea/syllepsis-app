import { displayTitle } from '../../lib/utils';
import type { SearchHit } from '../../types';

/** A hit's row title: its own title, else its first body line (BE-2), else the summary. */
export function searchHitTitle(hit: Pick<SearchHit, 'title' | 'first_line' | 'summary'>): string {
  return displayTitle(hit.title, hit.first_line, hit.summary);
}
