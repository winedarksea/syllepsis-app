// Wording for the editor's "possibly already in the book" banner. Kept apart from the component
// so the byte-offset to paragraph mapping and the sentence shapes are unit-testable.

import type { BookPosition, OverlapCandidate, PassageRange } from '../types';

/** Runs past this many are cut off with an ellipsis, so one long overlap keeps the line short. */
const MAX_LISTED_PARAGRAPH_RUNS = 4;
const CHAPTER_PATH_SEPARATOR = ' › ';
// Paragraphs are blocks separated by blank lines, the same split the backend's passage segmenter
// starts from.
const PARAGRAPH_SEPARATOR = /\n[ \t]*\n/;

const utf8Encoder = new TextEncoder();
// ignoreBOM keeps a leading U+FEFF in the decoded text, so decoded lengths match byte offsets.
const utf8Decoder = new TextDecoder('utf-8', { ignoreBOM: true });

// Counts paragraphs of the raw body, comments included: that is the text the editor shows.
/** 1-based paragraph holding character `characterIndex` of `text` (a JS string index). */
function paragraphNumberAt(text: string, characterIndex: number): number {
  // A sentinel character makes a position right after a separator count as the next paragraph.
  const prefixWithSentinel = `${text.slice(0, characterIndex)}\u0000`;
  return prefixWithSentinel.split(PARAGRAPH_SEPARATOR).filter((block) => block.trim() !== '').length;
}

/**
 * The 1-based paragraphs of `body` that a passage covers, or null when the range no longer holds
 * `expectedText` (the body changed since the backend read it), so a stale range never names the
 * wrong paragraph. Backend ranges are UTF-8 byte offsets; JS strings index UTF-16 units.
 */
export function paragraphSpanForPassage(
  body: string,
  range: PassageRange,
  expectedText: string,
): [number, number] | null {
  const bodyBytes = utf8Encoder.encode(body);
  if (range.byte_start >= range.byte_end || range.byte_end > bodyBytes.length) return null;
  const passageText = utf8Decoder.decode(bodyBytes.subarray(range.byte_start, range.byte_end));
  if (passageText !== expectedText) return null;
  const startIndex = utf8Decoder.decode(bodyBytes.subarray(0, range.byte_start)).length;
  const lastVisibleOffset = passageText.trimEnd().length - 1;
  const endIndex = startIndex + Math.max(lastVisibleOffset, 0);
  return [paragraphNumberAt(body, startIndex), paragraphNumberAt(body, endIndex)];
}

/** "3", "3–5" or "3, 5–6, 9", merging overlapping and adjacent spans. */
function formatParagraphRuns(spans: [number, number][]): string {
  const sorted = [...spans].sort((left, right) => left[0] - right[0]);
  const runs: [number, number][] = [];
  for (const [start, end] of sorted) {
    const last = runs[runs.length - 1];
    if (last && start <= last[1] + 1) last[1] = Math.max(last[1], end);
    else runs.push([start, end]);
  }
  const labels = runs
    .slice(0, MAX_LISTED_PARAGRAPH_RUNS)
    .map(([start, end]) => (start === end ? `${start}` : `${start}–${end}`));
  return runs.length > MAX_LISTED_PARAGRAPH_RUNS ? `${labels.join(', ')}, …` : labels.join(', ');
}

/** Where the candidate sits in the book: "Ch. 2 › Kitchen", "no chapter" or "unsorted". */
export function bookPositionLabel(position: BookPosition | null): string {
  if (position === null) return 'unsorted';
  if (position.chapter_path.length === 0) return 'no chapter';
  return position.chapter_path.join(CHAPTER_PATH_SEPARATOR);
}

/** One banner line: `before` + the candidate's title (a link) + `after`. */
export interface OverlapBannerLine {
  before: string;
  after: string;
}

/** The paragraphs of the open note named by the candidate's matches, e.g. "Paragraphs 3–5", or
 * null when none can be placed in `body`. */
function queryParagraphPhrase(candidate: OverlapCandidate, body: string): string | null {
  const spans = candidate.matches
    .map((match) => paragraphSpanForPassage(body, match.ranges[0], match.query_text))
    .filter((span): span is [number, number] => span !== null);
  if (spans.length === 0) return null;
  const runs = formatParagraphRuns(spans);
  const isSingleParagraph = /^\d+$/.test(runs);
  return `${isSingleParagraph ? 'paragraph' : 'paragraphs'} ${runs}`;
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** The sentence for one candidate; `body` is the open note's saved body the ranges point into. */
export function overlapBannerLine(candidate: OverlapCandidate, body: string): OverlapBannerLine {
  const location = ` (${bookPositionLabel(candidate.candidate_position)})`;
  const paragraphs = queryParagraphPhrase(candidate, body);
  switch (candidate.direction) {
    case 'mutual':
      return { before: 'Near-duplicate of ', after: location };
    case 'candidate_in_query':
      return {
        before: '',
        after: `${location} is repeated in ${paragraphs ? `${paragraphs} of ` : ''}this note`,
      };
    case 'query_in_candidate': {
      if (!paragraphs) return { before: 'Text from this note appears in ', after: location };
      const verb = paragraphs.startsWith('paragraphs') ? 'appear' : 'appears';
      return { before: `${capitalize(paragraphs)} ${verb} in `, after: location };
    }
  }
}
