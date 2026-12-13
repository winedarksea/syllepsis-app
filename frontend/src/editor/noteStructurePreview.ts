// What split and extract will produce, computed from the editor's text so both dialogs can
// preview the two notes before anything is written. Mirrors core's trimming
// (`app::commands::split` / `extract`) so the preview and the saved notes match.

import type { BodyTextRange } from './selectedTextLocation';

/** A suggested title is cut to this many characters. */
export const SUGGESTED_TITLE_MAX_CHARS = 80;
/** The original's preview shows this much text on each side of the link: short enough that the
 *  link stays in view in the preview pane, even on a phone. */
export const EXTRACT_PREVIEW_CONTEXT_CHARS = 160;

/** The new note's title when none is typed and the source note is untitled too; mirrors core's
 *  `UNTITLED_SOURCE_EXTRACT_TITLE`, so the previewed link label is the saved one. */
export const UNTITLED_SOURCE_EXTRACT_TITLE = 'Extract';

/** The title core gives an extracted note when none is typed (`extract_fallback_title`). */
export function extractFallbackTitle(sourceTitle: string): string {
  const trimmedSourceTitle = sourceTitle.trim();
  return trimmedSourceTitle ? `${trimmedSourceTitle} (extract)` : UNTITLED_SOURCE_EXTRACT_TITLE;
}

const LEADING_BLOCK_MARKER = /^[ \t]*(?:#{1,6}[ \t]+|>[ \t]?|[-*+][ \t]+|\d+[.)][ \t]+)/;
const ELLIPSIS = '…';

export interface SplitPreview {
  first: string;
  second: string;
}

/** The two notes a split at UTF-16 index `splitAt` leaves (core trims at the cut). */
export function splitPreview(body: string, splitAt: number): SplitPreview {
  return { first: body.slice(0, splitAt).trimEnd(), second: body.slice(splitAt).trimStart() };
}

export interface ExtractPreview {
  /** The range core moves: the selection without surrounding whitespace, which stays behind. */
  movedRange: BodyTextRange;
  movedText: string;
  /** The original's text before and after the link (shortened for display). */
  textBeforeLink: string;
  textAfterLink: string;
}

/** What extracting `range` moves, and what of the original surrounds the link left in its place. */
export function extractPreview(body: string, range: BodyTextRange): ExtractPreview {
  const selected = body.slice(range.start, range.end);
  const leadingWhitespace = selected.length - selected.trimStart().length;
  const trailingWhitespace = selected.length - selected.trimEnd().length;
  const movedRange = { start: range.start + leadingWhitespace, end: Math.max(range.start + leadingWhitespace, range.end - trailingWhitespace) };
  const before = body.slice(0, movedRange.start);
  const after = body.slice(movedRange.end);
  return {
    movedRange,
    movedText: body.slice(movedRange.start, movedRange.end),
    textBeforeLink: before.length > EXTRACT_PREVIEW_CONTEXT_CHARS ? ELLIPSIS + before.slice(-EXTRACT_PREVIEW_CONTEXT_CHARS) : before,
    textAfterLink: after.length > EXTRACT_PREVIEW_CONTEXT_CHARS ? after.slice(0, EXTRACT_PREVIEW_CONTEXT_CHARS) + ELLIPSIS : after,
  };
}

/** A title for the new note: the moved text's first line without its heading or list marker. */
export function suggestedTitleFromText(text: string): string {
  const firstLine = text.split('\n').find((line) => line.trim()) ?? '';
  const plain = firstLine.replace(LEADING_BLOCK_MARKER, '').trim();
  return plain.length > SUGGESTED_TITLE_MAX_CHARS ? plain.slice(0, SUGGESTED_TITLE_MAX_CHARS).trimEnd() + ELLIPSIS : plain;
}

/** A short line around `range` so the user can tell repeated occurrences apart. */
export function occurrenceContext(body: string, range: BodyTextRange, contextChars: number): string {
  const start = Math.max(0, range.start - contextChars);
  const end = Math.min(body.length, range.end + contextChars);
  const prefix = start > 0 ? ELLIPSIS : '';
  const suffix = end < body.length ? ELLIPSIS : '';
  return (prefix + body.slice(start, end) + suffix).replace(/\s+/g, ' ');
}
