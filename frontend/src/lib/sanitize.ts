// HTML sanitization for rendered note markdown and plugin output. Plugins (and especially
// third-party ones) are not trusted to produce safe markup, so every string is run through DOMPurify
// before it touches the DOM. Scripts, event handlers, and javascript:/data: link URLs are stripped.

import DOMPurify, { type Config } from 'dompurify';

// A deliberately broad-but-safe allowlist: enough for rendered code (spans/pre/code) and simple
// diagrams (inline SVG), while DOMPurify removes scripts, event handlers, and dangerous URLs.
// DOMPurify's default URI allowlist plus `syllepsis:` so note-to-note links survive for read mode
// to navigate. Overriding ALLOWED_URI_REGEXP replaces the default wholesale, so the default safe
// schemes are restated here; schemeless values (relative paths, fragments) stay allowed via the
// trailing alternatives, while javascript:/data: still fail to match.
const ALLOWED_LINK_URI_PATTERN =
  /^(?:(?:(?:f|ht)tps?|mailto|tel|callto|sms|cid|xmpp|matrix|syllepsis):|[^a-z]|[a-z+.-]+(?:[^a-z+.:-]|$))/i;

const CONFIG: Config = {
  USE_PROFILES: { html: true, svg: true },
  ADD_TAGS: ['use'],
  FORBID_TAGS: ['script', 'style', 'iframe', 'object', 'embed', 'form'],
  FORBID_ATTR: ['style'],
  ALLOWED_URI_REGEXP: ALLOWED_LINK_URI_PATTERN,
};

/** Sanitize plugin-produced HTML (code blocks, SVG, etc.) into a string safe to inject. */
export function sanitizeHtml(dirty: string): string {
  return DOMPurify.sanitize(dirty, CONFIG);
}
