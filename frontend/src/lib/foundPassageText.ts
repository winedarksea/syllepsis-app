// The markdown of a found search passage, for "Compare with draft": the passage's body range
// (checked against its fingerprint, see searchPassageRange.ts) widened to whole lines, so block
// markers before its first shown character (`## `, `- `) and closing markup after its last come
// with it. A range the note no longer fits falls back to what the search saw (its quote, else its
// excerpt), and says so rather than passing it off as the passage.

import type { SearchHitPassage } from '../types';
import { searchPassageLocation } from './searchPassageLanding';
import { resolveSearchPassageRange } from './searchPassageRange';

export interface FoundPassageText {
  text: string;
  /** False: the note changed since the search, and `text` is only the words the search found. */
  isWholePassage: boolean;
}

/** Core marks a cut excerpt with an ellipsis at either end. */
const EXCERPT_CUT_MARK = /^…|…$/g;

export function foundPassageText(body: string, passage: SearchHitPassage): FoundPassageText {
  const resolved = resolveSearchPassageRange(body, searchPassageLocation(passage));
  if (resolved) {
    const lineStart = body.lastIndexOf('\n', resolved.start - 1) + 1;
    const nextLineBreak = body.indexOf('\n', resolved.end);
    const lineEnd = nextLineBreak < 0 ? body.length : nextLineBreak;
    return { text: body.slice(lineStart, lineEnd), isWholePassage: true };
  }
  const text = body.includes(passage.quote) ? passage.quote : passage.excerpt.replace(EXCERPT_CUT_MARK, '').trim();
  return { text, isWholePassage: false };
}
