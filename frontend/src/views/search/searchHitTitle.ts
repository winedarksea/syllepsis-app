import { noteTitleOrFirstLineLabel } from '../../lib/noteLinkText';
import type { SearchHit } from '../../types';

/** A hit's row title: its own title, else its first body line (BE-2), else its summary. Also the
 * text of a link to the hit (the index never holds a PIN-locked note, so no neutral label). */
export function searchHitTitle(hit: Pick<SearchHit, 'title' | 'first_line' | 'summary'>): string {
  return noteTitleOrFirstLineLabel({ title: hit.title, firstLine: hit.first_line, summary: hit.summary });
}
