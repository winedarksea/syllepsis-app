// Click routing for links inside sanitized, injected HTML (read-mode notes, plugin output).
// Letting the webview follow any href (relative paths, unknown schemes) unloads the SPA and
// discards unsaved state, so every link click must be intercepted and routed here.

import { openUrl } from '@tauri-apps/plugin-opener';

export const NOTE_LINK_PREFIX = 'syllepsis://note/';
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

export interface RenderedLinkHandlers {
  /** Called for `syllepsis://note/<id>` links; omit where in-app note navigation is not offered. */
  openNote?: (noteId: string) => void;
  /** Called for `#fragment` links with the still-encoded fragment. */
  scrollToFragment?: (encodedFragment: string) => void;
}

/** Intercept a click on a rendered link. Returns true when the click was on a link (and its
 * default navigation and propagation were stopped), false when it was not a link click.
 * Propagation is stopped because rendered notes sit inside clickable containers (book view
 * opens the containing note on click); letting the click bubble would fire a second
 * `openEditor` that overrides the link's target. */
export function routeRenderedLinkClick(
  event: { target: EventTarget | null; preventDefault: () => void; stopPropagation: () => void },
  handlers: RenderedLinkHandlers,
): boolean {
  const href = hrefOfClickedLink(event.target);
  if (!href) return false;
  event.preventDefault();
  event.stopPropagation();
  if (href.startsWith(NOTE_LINK_PREFIX)) {
    const noteId = href.slice(NOTE_LINK_PREFIX.length);
    if (noteId) handlers.openNote?.(noteId);
    return true;
  }
  if (EXTERNAL_LINK_PATTERN.test(href)) {
    void openUrl(href);
    return true;
  }
  if (href.startsWith('#')) handlers.scrollToFragment?.(href.slice(1));
  return true;
}
