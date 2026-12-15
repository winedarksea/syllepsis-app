import { withoutHiddenMarkup } from './hiddenMarkup';

const PLACEHOLDER_TITLES = new Set(['New Note', 'New Title']);
/** What displayTitle shows when neither title, summary nor body yields one. */
export const UNTITLED_DISPLAY_TITLE = '(untitled)';

// `snake_case` -> `Title Case`, e.g. for classification/status enum values shown in list rows.
// Memoized: the same small set of enum values gets re-humanized on every render of every row in
// a list, so caching by input avoids repeating the same two regex passes over and over.
const humanizeCache = new Map<string, string>();
export function humanize(value: string): string {
  const cached = humanizeCache.get(value);
  if (cached !== undefined) return cached;
  const result = value.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase());
  humanizeCache.set(value, result);
  return result;
}

const DERIVED_TITLE_MAX_CHARS = 80;
/** List previews are clamped to two lines by CSS; this only bounds the text kept in the DOM. */
const PREVIEW_TEXT_MAX_CHARS = 280;

export function truncateWithEllipsis(text: string, maxChars: number): string {
  return text.length > maxChars ? text.slice(0, maxChars) + '…' : text;
}

export function isPlaceholderTitle(title: string): boolean {
  return !title || PLACEHOLDER_TITLES.has(title);
}

function firstNonEmptyLineIndex(lines: string[]): number {
  return lines.findIndex((line) => line.trim().length > 0);
}

// Lines that carry no prose in a preview: code fences, horizontal rules, table separator rows.
const STRUCTURAL_MARKDOWN_LINE = /^\s*(```|~~~|([-*_]\s*){3,}$|\|?[\s:|-]*-{3,}[\s:|-]*$)/;

/** Plain text of one markdown line: block markers, emphasis, code ticks and link syntax removed. */
export function stripMarkdownLine(line: string): string {
  if (STRUCTURAL_MARKDOWN_LINE.test(line)) return '';
  return line
    .replace(/^\s*(>\s*)+/, '')
    .replace(/^\s*#{1,6}\s+/, '')
    .replace(/^\s*([-*+]|\d+[.)])\s+/, '')
    .replace(/^\s*\[[ xX]\]\s+/, '')
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[\[([^\]|]+)(?:\|([^\]]+))?\]\]/g, (_match, target: string, alias?: string) => alias ?? target)
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/`([^`]*)`/g, '$1')
    .replace(/(\*\*|__|~~)(\S(?:.*?\S)?)\1/g, '$2')
    // Single markers only around whole words, so snake_case identifiers survive.
    .replace(/(^|[^\w*])([*_])(\S(?:.*?\S)?)\2(?![\w*])/g, '$1$3')
    .trim();
}

/** Stops once the preview cap is reached: rows render this for every note in a list. */
function plainTextOfLines(lines: string[]): string {
  const pieces: string[] = [];
  let collectedCharacters = 0;
  for (const line of lines) {
    if (collectedCharacters > PREVIEW_TEXT_MAX_CHARS) break;
    const stripped = stripMarkdownLine(line);
    if (!stripped) continue;
    pieces.push(stripped);
    collectedCharacters += stripped.length + 1;
  }
  return pieces.join(' ');
}

/** Markdown text flattened to one bounded plain-text line, for previews of excerpts. */
export function markdownToPlainPreview(text: string | null | undefined): string {
  return truncateWithEllipsis(plainTextOfLines((text ?? '').split('\n')), PREVIEW_TEXT_MAX_CHARS);
}

/** The stored title as it is, or one borrowed from the summary or body. A borrowed title never
 * holds text the rendered note hides (comments, cloze answers). */
export function displayTitle(title: string, summary?: string, body?: string): string {
  if (!isPlaceholderTitle(title)) return title;
  if (summary) {
    const line = withoutHiddenMarkup(summary).split('\n')[0].trim();
    if (line) return truncateWithEllipsis(line, DERIVED_TITLE_MAX_CHARS);
  }
  if (body) {
    const lines = withoutHiddenMarkup(body).split('\n');
    const index = firstNonEmptyLineIndex(lines);
    const stripped = index === -1 ? '' : stripMarkdownLine(lines[index]);
    if (stripped) return truncateWithEllipsis(stripped, DERIVED_TITLE_MAX_CHARS);
  }
  return UNTITLED_DISPLAY_TITLE;
}

/** The title a note list row shows. PIN-locked notes use only the stored title so no body text leaks. */
export function noteListTitle(note: { title: string; summary?: string; body?: string; pin_locked?: boolean }): string {
  return note.pin_locked ? displayTitle(note.title) : displayTitle(note.title, note.summary, note.body);
}

/** The lines left after dropping the first non-empty one (the one displayTitle borrowed). */
function linesAfterFirstNonEmpty(lines: string[]): string[] {
  return lines.slice(firstNonEmptyLineIndex(lines) + 1);
}

/**
 * Plain-text preview to show under `displayTitle(title, summary, body)`. Prefers the summary,
 * then the body; whichever line displayTitle borrowed as the title is left out so it does not
 * show twice. Undefined when nothing is left.
 */
export function derivePreviewText(title: string, summary?: string, body?: string): string | undefined {
  const summaryLines = withoutHiddenMarkup(summary ?? '').split('\n');
  const bodyLines = withoutHiddenMarkup(body ?? '').split('\n');
  const summaryHasText = firstNonEmptyLineIndex(summaryLines) !== -1;
  let candidateSources: string[][];
  if (!isPlaceholderTitle(title)) {
    candidateSources = [summaryLines, bodyLines];
  } else if (summaryHasText) {
    candidateSources = [linesAfterFirstNonEmpty(summaryLines), bodyLines];
  } else {
    const titleLineIndex = firstNonEmptyLineIndex(bodyLines);
    const titleCameFromBody = titleLineIndex !== -1 && stripMarkdownLine(bodyLines[titleLineIndex]) !== '';
    candidateSources = [titleCameFromBody ? bodyLines.slice(titleLineIndex + 1) : bodyLines];
  }
  const shownTitle = displayTitle(title, summary, body);
  const preview = candidateSources
    .map(plainTextOfLines)
    .find((text) => text && text !== shownTitle);
  return preview ? truncateWithEllipsis(preview, PREVIEW_TEXT_MAX_CHARS) : undefined;
}
