// A note's prose as plain text: its first or last sentence, for showing a passage next to its
// neighbours, or its opening. Only prose counts: code, tables and images have no sentence to read across.

import { withoutHiddenMarkup } from './hiddenMarkup';
import { stripMarkdownLine, truncateWithEllipsis } from './utils';

const PROSE_SENTENCE_CONFIG = {
  /** Longer sentences keep the end nearest the neighbour. */
  maxChars: 240,
  /** A shorter one ("Yes.", or a break after "Dr.") takes its neighbouring sentence too. */
  minChars: 12,
} as const;

const CODE_FENCE_LINE = /^\s*(```|~~~)/;
const TABLE_ROW_LINE = /^\s*\|(?!\|)/;
const HEADING_LINE = /^\s*#{1,6}\s/;
const LIST_ITEM_LINE = /^\s*([-*+]|\d+[.)])\s+/;
const IMAGE_ONLY_LINE = /^\s*!\[[^\]]*\]\([^)]*\)\s*$/;
const QUOTE_MARKERS = /^\s*(>\s*)+/;
const INLINE_HTML_TAGS = /<\/?[a-z][^>]*>/gi;

/** The note's paragraphs and list items in order; its headings only when it has nothing else. */
function proseBlocks(markdown: string): string[] {
  const paragraphs: string[] = [];
  const headings: string[] = [];
  let openLines: string[] = [];
  let insideCodeFence = false;
  const closeParagraph = () => {
    const text = stripMarkdownLine(openLines.join(' '));
    if (text) paragraphs.push(text);
    openLines = [];
  };
  const visibleMarkdown = withoutHiddenMarkup(markdown).replace(INLINE_HTML_TAGS, '');
  for (const rawLine of visibleMarkdown.split('\n')) {
    const line = rawLine.replace(QUOTE_MARKERS, '');
    if (CODE_FENCE_LINE.test(line)) {
      closeParagraph();
      insideCodeFence = !insideCodeFence;
    } else if (insideCodeFence) {
      continue;
    } else if (HEADING_LINE.test(line)) {
      closeParagraph();
      headings.push(stripMarkdownLine(line));
    } else if (TABLE_ROW_LINE.test(line) || IMAGE_ONLY_LINE.test(line) || !stripMarkdownLine(line)) {
      closeParagraph();
    } else {
      if (LIST_ITEM_LINE.test(line)) closeParagraph();
      openLines.push(line.trim());
    }
  }
  closeParagraph();
  return paragraphs.length > 0 ? paragraphs : headings.filter(Boolean);
}

function sentencesOf(paragraph: string): string[] {
  const segmenter = new Intl.Segmenter(undefined, { granularity: 'sentence' });
  return Array.from(segmenter.segment(paragraph), ({ segment }) => segment);
}

/** Null when the markdown holds no prose. */
export function firstProseSentence(markdown: string): string | null {
  const paragraph = proseBlocks(markdown)[0];
  if (!paragraph) return null;
  let text = '';
  for (const sentence of sentencesOf(paragraph)) {
    text += sentence;
    if (text.trim().length >= PROSE_SENTENCE_CONFIG.minChars) break;
  }
  return truncateWithEllipsis(text.trim(), PROSE_SENTENCE_CONFIG.maxChars);
}

/** Null when the markdown holds no prose. */
export function lastProseSentence(markdown: string): string | null {
  const paragraph = proseBlocks(markdown).at(-1);
  if (!paragraph) return null;
  let text = '';
  for (const sentence of sentencesOf(paragraph).reverse()) {
    text = sentence + text;
    if (text.trim().length >= PROSE_SENTENCE_CONFIG.minChars) break;
  }
  const trimmed = text.trim();
  return trimmed.length > PROSE_SENTENCE_CONFIG.maxChars
    ? `…${trimmed.slice(-PROSE_SENTENCE_CONFIG.maxChars).trimStart()}`
    : trimmed;
}

/** The note's prose from its start, at most `maxChars` (plus an ellipsis); null when it holds none. */
export function openingProse(markdown: string, maxChars: number): string | null {
  return truncateWithEllipsis(proseBlocks(markdown).join(' '), maxChars) || null;
}
