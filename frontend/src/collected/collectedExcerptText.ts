// What a collected note or passage shows of itself, always taken from the note's current text with
// `||cloze||` answers and `%%comments%%` masked. A search hit's own excerpt is shown only when those
// exact words are still visible in the note: text hidden since it was collected must not show.

import { withoutHiddenMarkup } from '../lib/hiddenMarkup';
import { openingProse } from '../lib/proseSentences';
import { markdownToPlainPreview, stripMarkdownLine, truncateWithEllipsis } from '../lib/utils';
import type { NoteDto, SearchHitPassage } from '../types';

export const COLLECTED_EXCERPT_CONFIG = {
  maxChars: 240,
  /** Text kept before the passage's own words when its paragraph is too long to show whole. */
  leadingContextChars: 40,
} as const;

/** Core marks a cut excerpt with an ellipsis at either end. */
const EXCERPT_CUT_MARK = /^…|…$/g;
const PARAGRAPH_BREAK = /\n\s*\n/;

/** Plain text on one line. */
function flattened(markdown: string): string {
  return markdown.split('\n').map(stripMarkdownLine).join(' ').replace(/\s+/g, ' ').trim();
}

/** The words around `quote` in its paragraph, cut to the excerpt's length. */
function paragraphExcerpt(paragraph: string, quote: string): string {
  const { maxChars, leadingContextChars } = COLLECTED_EXCERPT_CONFIG;
  const text = flattened(paragraph);
  const quoteStart = Math.max(0, text.indexOf(flattened(quote)));
  const start = text.length <= maxChars || quoteStart <= leadingContextChars ? 0 : quoteStart - leadingContextChars;
  return (start > 0 ? '…' : '') + truncateWithEllipsis(text.slice(start), maxChars);
}

/** The passage as the note shows it now, or null when its words are gone or hidden. */
export function currentPassageExcerpt(body: string, passage: Pick<SearchHitPassage, 'quote' | 'excerpt'>): string | null {
  const visibleBody = withoutHiddenMarkup(body);
  const wholeExcerpt = flattened(passage.excerpt.replace(EXCERPT_CUT_MARK, ''));
  if (wholeExcerpt && flattened(visibleBody).includes(wholeExcerpt)) return passage.excerpt;
  const quote = withoutHiddenMarkup(passage.quote).trim();
  const paragraph = quote ? visibleBody.split(PARAGRAPH_BREAK).find((candidate) => candidate.includes(quote)) : undefined;
  return paragraph === undefined ? null : paragraphExcerpt(paragraph, quote) || null;
}

/** The note's summary, else its opening prose; null when that says no more than `shownTitle`. Not
 * for tables, whose text is in their cells. */
export function noteExcerpt(note: Pick<NoteDto, 'summary' | 'body'>, shownTitle: string): string | null {
  const { maxChars } = COLLECTED_EXCERPT_CONFIG;
  const summary = truncateWithEllipsis(markdownToPlainPreview(withoutHiddenMarkup(note.summary)), maxChars);
  return [summary, openingProse(note.body, maxChars)].find((text) => text && text !== shownTitle) || null;
}
