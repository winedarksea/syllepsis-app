// Search "Open here": where in a note a search passage lands. Search knows the passage (heading,
// excerpt, verbatim quote) and the query; the editor knows the rendered note. Read-mode Find
// counts and highlights in the rendered text (editor/renderedFindText), so every position here is
// in that text: a link URL or a %%comment%% holding the pattern cannot shift the match index.

import { findLiteralMatches, normalizeFindPattern, type EditorFindMatch } from '../editor/find';
import { collapseWhitespace, type RenderedFindText, type RenderedHeading } from '../editor/renderedFindText';
import type { SearchHitPassage } from '../types';
import type { SearchPassageLocation } from './searchPassageRange';
import { wordsInText } from './wordsInText';

/** What Search hands the editor for one passage. */
export interface SearchPassageLanding {
  /** Verbatim text of the passage (`SearchHitPassage.quote`), used to find where it is. */
  quote: string;
  /** Nearest heading above the passage; tells repeated quotes apart. */
  heading: string | null;
  /** Display excerpt around the match; tells apart a short quote (one word) repeated in a section. */
  excerpt: string;
  /** What Find is prefilled with: the query words found in the quote, else the quote. */
  findPattern: string;
  /** Where the whole passage was in the body, for marking it; null for passages stored before
   * core sent `passage_range`. */
  passageLocation: SearchPassageLocation | null;
}

/** Where Find opens: the pattern and the index of the match inside the passage. */
export interface PassageFindTarget {
  pattern: string;
  matchIndex: number;
}

/** Query words for the Find pattern: letters and digits, longest first (most specific). */
function queryWordsLongestFirst(query: string): string[] {
  return wordsInText(query).sort((left, right) => right.length - left.length);
}

/** Find shows "n of m" for what the reader searched, so the whole query or one of its words wins
 * over the quote; a meaning passage has no query word in it, so Find shows the quote itself. */
export function findPatternForPassage(query: string, passage: SearchHitPassage): string {
  if (passage.match_kind === 'meaning') return passage.quote;
  const lowerQuote = passage.quote.toLowerCase();
  const candidates = [query.trim(), ...queryWordsLongestFirst(query)];
  return candidates.find((candidate) => candidate && lowerQuote.includes(candidate.toLowerCase())) ?? passage.quote;
}

/** Collected-notes entries persisted by older builds lack both fields. */
export function searchPassageLocation(passage: SearchHitPassage): SearchPassageLocation | null {
  const range = passage.passage_range;
  const fingerprint = passage.passage_fingerprint;
  return range && fingerprint !== undefined && fingerprint !== null ? { range, fingerprint } : null;
}

export function searchPassageLanding(query: string, passage: SearchHitPassage): SearchPassageLanding {
  return {
    quote: passage.quote, heading: passage.heading, excerpt: passage.excerpt,
    findPattern: findPatternForPassage(query, passage),
    passageLocation: searchPassageLocation(passage),
  };
}

/** Core marks a cut excerpt with an ellipsis at either end; the rest is the note's rendered text. */
const EXCERPT_CUT_MARK = /^…|…$/g;

function sectionHeadingAt(headings: RenderedHeading[], position: number): string | null {
  let current: string | null = null;
  for (const heading of headings) {
    if (heading.start > position) break;
    current = heading.text.toLowerCase();
  }
  return current;
}

/** `text` lowercased (as Find matches) with whitespace runs collapsed, and for each kept char its
 * index in `text`: an excerpt's line breaks need not match the rendered text's. */
function collapsedLowercaseText(text: string): { collapsed: string; originalIndexes: number[] } {
  const lower = text.toLowerCase();
  let collapsed = '';
  const originalIndexes: number[] = [];
  for (let index = 0; index < lower.length; index++) {
    const isSpace = /\s/.test(lower[index]);
    if (isSpace && (collapsed === '' || collapsed.endsWith(' '))) continue;
    collapsed += isSpace ? ' ' : lower[index];
    originalIndexes.push(index);
  }
  return { collapsed, originalIndexes };
}

/** Where the passage excerpt occurs in `text`, as ranges of `text`. */
function excerptRanges(text: string, excerpt: string): EditorFindMatch[] {
  const wanted = collapseWhitespace(excerpt.replace(EXCERPT_CUT_MARK, '')).toLowerCase();
  if (!wanted) return [];
  const { collapsed, originalIndexes } = collapsedLowercaseText(text);
  const ranges: EditorFindMatch[] = [];
  for (let found = collapsed.indexOf(wanted); found >= 0; found = collapsed.indexOf(wanted, found + 1)) {
    ranges.push({ start: originalIndexes[found], end: originalIndexes[found + wanted.length - 1] + 1 });
  }
  return ranges;
}

/** Keeps the candidates that pass `keep`, unless none does (then that clue cannot decide). */
function narrowedBy(candidates: EditorFindMatch[], keep: (candidate: EditorFindMatch) => boolean): EditorFindMatch[] {
  const kept = candidates.filter(keep);
  return kept.length > 0 ? kept : candidates;
}

/** A quote can recur (a repeated sentence, a one-word quote): the occurrence inside the located
 * passage is it; without one, the occurrence under the passage's heading and inside its excerpt;
 * when the clues cannot decide, the first. */
function passageOccurrence(
  rendered: RenderedFindText, quoteOccurrences: EditorFindMatch[], landing: SearchPassageLanding,
  passageInText: EditorFindMatch | null,
): EditorFindMatch {
  const occurrences = passageInText
    ? narrowedBy(quoteOccurrences, (occurrence) => passageInText.start <= occurrence.start && occurrence.end <= passageInText.end)
    : quoteOccurrences;
  if (occurrences.length === 1) return occurrences[0];
  const wantedHeading = landing.heading === null ? null : collapseWhitespace(landing.heading).toLowerCase();
  const underHeading = narrowedBy(
    occurrences, (occurrence) => sectionHeadingAt(rendered.headings, occurrence.start) === wantedHeading,
  );
  if (underHeading.length === 1) return underHeading[0];
  const excerpts = excerptRanges(rendered.text, landing.excerpt);
  return narrowedBy(underHeading, (occurrence) => excerpts.some(
    (excerpt) => excerpt.start < occurrence.end && occurrence.start < excerpt.end,
  ))[0];
}

/** `null` when the quote is no longer in the note (it changed since the search). `passageInText`
 * is the passage located from its range (searchPassageRange), when that succeeded. */
export function locatePassageFindTarget(
  rendered: RenderedFindText, landing: SearchPassageLanding, passageInText: EditorFindMatch | null = null,
): PassageFindTarget | null {
  const quote = normalizeFindPattern(landing.quote);
  const quoteOccurrences = findLiteralMatches(rendered.text, quote);
  if (quoteOccurrences.length === 0) return null;
  const passageQuote = passageOccurrence(rendered, quoteOccurrences, landing, passageInText);
  const preferredPattern = normalizeFindPattern(landing.findPattern);
  const offsetInQuote = preferredPattern ? quote.toLowerCase().indexOf(preferredPattern.toLowerCase()) : -1;
  const pattern = offsetInQuote >= 0 ? preferredPattern : quote;
  const targetStart = passageQuote.start + Math.max(offsetInQuote, 0);
  // Find's matches never overlap, so the target may sit inside a match rather than start one.
  const matchIndex = findLiteralMatches(rendered.text, pattern).findIndex((match) => match.end > targetStart);
  return matchIndex >= 0 ? { pattern, matchIndex } : null;
}
