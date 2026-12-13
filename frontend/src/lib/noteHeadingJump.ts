// Following `syllepsis://note/<id>#<heading-slug>`: the link click records which heading to land
// on, the editor opens the note, and once its body is on screen it scrolls to that heading
// (useNoteHeadingJump). Kept out of the main store so opening a note stays one plain call.
//
// The heading is found in what is on screen, not in the markdown: the rendered headings' text is
// slugged with the shared rule (uniqueHeadingSlugs), which the backend applies to the same
// visible headings when it hands out passage slugs, so both count repeats alike.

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

/** The heading element inside `container` whose slug is `headingSlug`, or null. Slugs are
 * compared after percent-decoding, since a hand-written link may encode its fragment. */
export function findRenderedHeadingBySlug(container: ParentNode, headingSlug: string): HTMLElement | null {
  let wantedSlug = headingSlug;
  try {
    wantedSlug = decodeURIComponent(headingSlug);
  } catch {
    // Malformed percent-encoding: compare the fragment as written.
  }
  const headings = Array.from(container.querySelectorAll<HTMLElement>(RENDERED_HEADING_SELECTOR));
  const slugs = uniqueHeadingSlugs(headings.map((heading) => heading.textContent ?? ''));
  const index = slugs.indexOf(wantedSlug);
  return index === -1 ? null : headings[index];
}

/** What the reader is told when the linked heading is gone (renamed or removed). */
export function missingHeadingNotice(headingSlug: string): string {
  return `This note no longer has the heading the link pointed to (#${headingSlug}), so it opened at the top.`;
}
