// Following `syllepsis://note/<id>#<heading-slug>`: the link click records which heading to land
// on, the editor opens the note, and once its body is on screen it scrolls to that heading
// (useNoteHeadingJump). Kept out of the main store so opening a note stays one plain call.
//
// The heading is found in what is on screen, not in the markdown: the rendered headings' text is
// slugged with the shared rule (uniqueHeadingSlugs), which the backend applies to the same
// visible headings when it hands out passage slugs, so both count repeats alike. Read mode has
// already dropped `%%comments%%`; Edit mode shows them as text, so headings inside one are
// skipped there, as the backend skips them (markdown::visible_heading_spans).

import { create } from 'zustand';
import { uniqueHeadingSlugs } from './noteLinks';

export interface NoteHeadingJumpRequest {
  noteId: string;
  headingSlug: string;
  /** Differs per request, so following the same link twice scrolls twice. */
  token: number;
}

interface NoteHeadingJumpState {
  pendingJump: NoteHeadingJumpRequest | null;
}

export const useNoteHeadingJumpStore = create<NoteHeadingJumpState>(() => ({ pendingJump: null }));

let nextHeadingJumpToken = 1;

/** Ask the editor to land on `headingSlug` once `noteId` is shown. Replaces any older request. */
export function requestNoteHeadingJump(noteId: string, headingSlug: string): void {
  useNoteHeadingJumpStore.setState({ pendingJump: { noteId, headingSlug, token: nextHeadingJumpToken++ } });
}

/** Clears the request with `token` only: a newer one raised meanwhile stays pending. */
export function consumeNoteHeadingJump(token: number): void {
  useNoteHeadingJumpStore.setState((state) => (state.pendingJump?.token === token ? { pendingJump: null } : {}));
}

const RENDERED_HEADING_SELECTOR = 'h1, h2, h3, h4, h5, h6';
/** A `%%comment%%` span, as core's dialect matches it: shortest, across lines. */
const COMMENT_SPAN_PATTERN = /%%[\s\S]*?%%/g;
/** Joins block texts the way the markdown separates blocks, so a comment spans blocks alike. */
const BLOCK_TEXT_SEPARATOR = '\n';

/** The headings of an Edit-mode body (comments shown as text) a reader would see: block by block,
 * dropping any heading that overlaps a `%%…%%` span, as core does. */
function headingsOutsideCommentSpans(container: Element): HTMLElement[] {
  const blocks = Array.from(container.children) as HTMLElement[];
  const headingRanges: { heading: HTMLElement; start: number; end: number }[] = [];
  let joinedText = '';
  for (const block of blocks) {
    const start = joinedText.length;
    joinedText += (block.textContent ?? '') + BLOCK_TEXT_SEPARATOR;
    if (block.matches(RENDERED_HEADING_SELECTOR)) headingRanges.push({ heading: block, start, end: joinedText.length - 1 });
  }
  const commentRanges = Array.from(joinedText.matchAll(COMMENT_SPAN_PATTERN), (match) => ({
    start: match.index, end: match.index + match[0].length,
  }));
  return headingRanges
    .filter(({ start, end }) => !commentRanges.some((comment) => comment.start < end && start < comment.end))
    .map(({ heading }) => heading);
}

/** The heading element inside `container` whose slug is `headingSlug`, or null. Slugs are
 * compared after percent-decoding, since a hand-written link may encode its fragment.
 * `commentsShownAsText`: the body is Edit mode's, where `%%comments%%` are still on screen. */
export function findRenderedHeadingBySlug(
  container: Element,
  headingSlug: string,
  commentsShownAsText = false,
): HTMLElement | null {
  let wantedSlug = headingSlug;
  try {
    wantedSlug = decodeURIComponent(headingSlug);
  } catch {
    // Malformed percent-encoding: compare the fragment as written.
  }
  const headings = commentsShownAsText
    ? headingsOutsideCommentSpans(container)
    : Array.from(container.querySelectorAll<HTMLElement>(RENDERED_HEADING_SELECTOR));
  const slugs = uniqueHeadingSlugs(headings.map((heading) => heading.textContent ?? ''));
  const index = slugs.indexOf(wantedSlug);
  return index === -1 ? null : headings[index];
}

/** What the reader is told when the note cannot show headings where it opened (Source mode, a
 * drawing, table or picture, a locked note), or its body never appeared. */
export function headingJumpUnavailableNotice(headingSlug: string): string {
  return `The heading the link pointed to (#${headingSlug}) cannot be shown here, so the note opened at the top.`;
}

/** What the reader is told when the linked heading is gone (renamed or removed). */
export function missingHeadingNotice(headingSlug: string): string {
  return `This note no longer has the heading the link pointed to (#${headingSlug}), so it opened at the top.`;
}
