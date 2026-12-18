// Where a search passage sits in Read mode's rendered text, from core's `passage_range` (UTF-8
// bytes of the note body, first to last shown character).
//
// Markdown offsets do not map onto rendered text by arithmetic: markup, comments, escapes, clozes
// and note-link titles all change lengths, and only core's renderer knows how. So the body is
// rendered a second time with a private-use sentinel character inserted at each end of the range
// (the range ends sit at shown characters, never inside block markers, so a sentinel cannot
// change how a line parses). Where the sentinels come out in that text, minus the sentinels, is
// the passage in the text Read shows. The marked render must equal the shown text once the
// sentinels are dropped; anything else (the sentinel landed in a cloze's hidden answer or a link
// target, a note-link mention stopped resolving) yields null, never a guessed position.
//
// Before any of that, the range must still fit the body: its bytes must hash to the fingerprint
// core sent (an edit before the passage shifts every offset, one inside changes the text).
//
// Known misses (all fall back to the quote-only landing): a range end inside a `||cloze||` or a
// `@mention`; a body that already holds a sentinel character; any edit to the passage, or before
// it, since the search; passages stored by builds older than the range.

import { resolvePassageRange, type ResolvedPassageRange } from '../editor/overlapBannerText';
import type { RenderedFindText } from '../editor/renderedFindText';
import type { PassageRange } from '../types';
import { api } from './api';
import { passageFingerprint } from './passageFingerprint';
import { sanitizeNoteHtml } from './sanitize';
import { locatePassageFindTarget, type PassageFindTarget, type SearchPassageLanding } from './searchPassageLanding';

/** Private-use characters: plain text to markdown, never typed by a reader in practice. */
export const PASSAGE_START_SENTINEL = '';
export const PASSAGE_END_SENTINEL = '';

/** A passage as a range of `RenderedFindText.text`, for the markdown that text was rendered from. */
export interface RenderedPassageRange {
  markdown: string;
  start: number;
  end: number;
}

/** Where a passage was at search time (`SearchHitPassage.passage_range` and its fingerprint). */
export interface SearchPassageLocation {
  range: PassageRange;
  fingerprint: number;
}

/**
 * The body range of a passage, or null when it no longer fits: out of bounds, splitting a
 * character, or holding other text than at search time (the note changed since).
 */
export function resolveSearchPassageRange(
  body: string, location: SearchPassageLocation | null,
): ResolvedPassageRange | null {
  if (!location) return null;
  const resolved = resolvePassageRange(body, location.range);
  return resolved && passageFingerprint(resolved.text) === location.fingerprint ? resolved : null;
}

/** `body` with the sentinels around `range`; null when the body already holds one. */
export function markdownWithPassageSentinels(body: string, range: ResolvedPassageRange): string | null {
  if (body.includes(PASSAGE_START_SENTINEL) || body.includes(PASSAGE_END_SENTINEL)) return null;
  return `${body.slice(0, range.start)}${PASSAGE_START_SENTINEL}${body.slice(range.start, range.end)}`
    + `${PASSAGE_END_SENTINEL}${body.slice(range.end)}`;
}

function occursOnce(text: string, character: string): boolean {
  const first = text.indexOf(character);
  return first >= 0 && text.indexOf(character, first + 1) < 0;
}

/**
 * The passage's range in `shownText` from the text of the sentinel-marked render, or null when
 * the sentinels did not both come out once and in order, or the marked text minus the sentinels
 * is not exactly `shownText` (the sentinels changed the rendering).
 */
export function passageRangeFromMarkedText(
  markedText: string, shownText: string,
): { start: number; end: number } | null {
  if (!occursOnce(markedText, PASSAGE_START_SENTINEL) || !occursOnce(markedText, PASSAGE_END_SENTINEL)) return null;
  const start = markedText.indexOf(PASSAGE_START_SENTINEL);
  const endSentinel = markedText.indexOf(PASSAGE_END_SENTINEL);
  if (endSentinel < start) return null;
  const withoutSentinels = markedText.slice(0, start) + markedText.slice(start + 1, endSentinel)
    + markedText.slice(endSentinel + 1);
  if (withoutSentinels !== shownText) return null;
  // The end sentinel's index counts the start sentinel before it.
  const end = endSentinel - 1;
  return end > start ? { start, end } : null;
}

/** The text nodes of `html` joined, as `readRenderedFindText` reads the live Read body. Parsed
 * in a document with no browsing context, so images do not load and nothing runs. */
function textOfRenderedHtml(html: string): string {
  const inertDocument = document.implementation.createHTMLDocument('');
  const container = inertDocument.createElement('div');
  container.innerHTML = html;
  return container.textContent ?? '';
}

/** The passage in `rendered.text`, or null when the range does not fit or cannot be mapped. */
export async function locateRenderedPassage(
  rendered: RenderedFindText, location: SearchPassageLocation | null,
): Promise<RenderedPassageRange | null> {
  const resolved = resolveSearchPassageRange(rendered.markdown, location);
  if (!resolved) return null;
  const markedMarkdown = markdownWithPassageSentinels(rendered.markdown, resolved);
  if (markedMarkdown === null) return null;
  let markedHtml: string;
  try {
    markedHtml = sanitizeNoteHtml(await api.renderNoteMarkdown({ markdown: markedMarkdown }));
  } catch {
    // The shown render succeeded moments ago; a failed second render only loses the highlight.
    return null;
  }
  const located = passageRangeFromMarkedText(textOfRenderedHtml(markedHtml), rendered.text);
  return located && { markdown: rendered.markdown, ...located };
}

/** What a landing shows: Find on the passage's match and the passage marked. Each may be missing
 * on its own; both null means the passage is no longer in the note. */
export interface SearchPassageArrival {
  findTarget: PassageFindTarget | null;
  passageHighlight: RenderedPassageRange | null;
}

export async function arriveAtSearchPassage(
  rendered: RenderedFindText, landing: SearchPassageLanding,
): Promise<SearchPassageArrival> {
  const passageHighlight = await locateRenderedPassage(rendered, landing.passageLocation);
  return { findTarget: locatePassageFindTarget(rendered, landing, passageHighlight), passageHighlight };
}
