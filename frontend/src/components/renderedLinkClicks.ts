// Click routing for links inside sanitized, injected HTML (read-mode notes, plugin output).
// Letting the webview follow any href (relative paths, unknown schemes) unloads the SPA and
// discards unsaved state, so every link click must be intercepted and routed here.

import { openUrl } from '@tauri-apps/plugin-opener';
import { api } from '../lib/api';
import { requestNoteHeadingJump } from '../lib/noteHeadingJump';
import { NOTE_LINK_URL_PREFIX, parseNoteLinkUrl } from '../lib/noteLinks';

const XLINK_NAMESPACE = 'http://www.w3.org/1999/xlink';
const EXTERNAL_LINK_PATTERN = /^(https?:|mailto:)/i;

/** The href of the anchor enclosing `target`, or null when the click was not on a link.
 * SVG anchors may carry only `xlink:href`, which `a[href]` does not match, so both the plain
 * and the xlink attribute are read. */
export function hrefOfClickedLink(target: EventTarget | null): string | null {
  if (!(target instanceof Element)) return null;
  let anchor: Element | null = target.closest('a');
  while (anchor) {
    const href = anchor.getAttribute('href') ?? anchor.getAttributeNS(XLINK_NAMESPACE, 'href');
    if (href) return href;
    anchor = anchor.parentElement?.closest('a') ?? null;
  }
  return null;
}

/** Open the note a link names, or the note it was merged into (`resolve_note_link` follows
 * `merged_into` and purge-time redirects). When nothing exists under the id, or the lookup itself
 * fails, the original id is opened so the editor reports the real problem instead of the click
 * doing nothing. A `headingSlug` asks the editor to land on that heading (lib/noteHeadingJump). */
export async function openLinkedNoteFollowingMerges(
  noteId: string,
  openNote: (noteId: string) => void,
  headingSlug: string | null = null,
) {
  let resolvedNoteId: string | null = null;
  try {
    resolvedNoteId = await api.resolveNoteLink(noteId);
  } catch (resolveError) {
    console.error('resolve_note_link failed', resolveError);
  }
  const openedNoteId = resolvedNoteId ?? noteId;
  if (headingSlug) requestNoteHeadingJump(openedNoteId, headingSlug);
  openNote(openedNoteId);
}

/** Follows `href` when it is a note link (merges and its heading included); false when it is not
 * one, so the caller can handle the link another way. */
export function followNoteLinkUrl(href: string, openNote: (noteId: string) => void): boolean {
  const noteLink = parseNoteLinkUrl(href);
  if (!noteLink) return false;
  void openLinkedNoteFollowingMerges(noteLink.noteRef, openNote, noteLink.headingSlug);
  return true;
}

export interface RenderedLinkHandlers {
  /** Called for `syllepsis://note/<id>` links (with the id a merged note now lives under); omit
   * where in-app note navigation is not offered. */
  openNote?: (noteId: string) => void;
  /** Called for `#fragment` links with the still-encoded fragment. */
  scrollToFragment?: (encodedFragment: string) => void;
}

/** Intercept a click on a rendered link. Returns true when the click was on a link (and its
 * default navigation was prevented), false when it was not a link click.
 * Propagation is stopped only when the click is handled here: rendered notes sit inside
 * clickable containers (book view opens the containing note), and a bubbling click would fire a
 * second `openEditor` that overrides the link's target. Unhandled links still reach the container. */
export function routeRenderedLinkClick(
  event: { target: EventTarget | null; preventDefault: () => void; stopPropagation: () => void },
  handlers: RenderedLinkHandlers,
): boolean {
  const href = hrefOfClickedLink(event.target);
  if (!href) return false;
  event.preventDefault();
  if (href.startsWith(NOTE_LINK_URL_PREFIX)) {
    // The `#heading-slug` is not part of the id: opening `id#slug` would find no note.
    if (handlers.openNote && followNoteLinkUrl(href, handlers.openNote)) event.stopPropagation();
    return true;
  }
  if (EXTERNAL_LINK_PATTERN.test(href)) {
    event.stopPropagation();
    void openUrl(href);
    return true;
  }
  if (href.startsWith('#') && handlers.scrollToFragment) {
    event.stopPropagation();
    handlers.scrollToFragment(href.slice(1));
  }
  return true;
}
