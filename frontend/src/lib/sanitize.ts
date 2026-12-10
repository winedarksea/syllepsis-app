// HTML sanitization for rendered note markdown and plugin output. Plugins (and especially
// third-party ones) are not trusted to produce safe markup, so every string is run through DOMPurify
// before it touches the DOM. Scripts, event handlers, and javascript:/data: link URLs are stripped.

import DOMPurify, { type Config } from 'dompurify';

// A deliberately broad-but-safe allowlist: enough for rendered code (spans/pre/code) and simple
// diagrams (inline SVG), while DOMPurify removes scripts, event handlers, and dangerous URLs.
const SHARED_CONFIG: Config = {
  USE_PROFILES: { html: true, svg: true },
  ADD_TAGS: ['use'],
  FORBID_TAGS: ['script', 'style', 'iframe', 'object', 'embed', 'form'],
  FORBID_ATTR: ['style'],
};

// DOMPurify's default URI allowlist plus `syllepsis:` so note-to-note links survive for read mode
// to navigate. Overriding ALLOWED_URI_REGEXP replaces the default wholesale, so the default safe
// schemes are restated here; schemeless values (relative paths, fragments) stay allowed via the
// trailing alternatives, while javascript:/data: still fail to match.
const NOTE_LINK_URI_PATTERN =
  /^(?:(?:(?:f|ht)tps?|mailto|tel|callto|sms|cid|xmpp|matrix|syllepsis):|[^a-z]|[a-z+.-]+(?:[^a-z+.:-]|$))/i;

const NOTE_CONFIG: Config = { ...SHARED_CONFIG, ALLOWED_URI_REGEXP: NOTE_LINK_URI_PATTERN };

// Markdown and plugin HTML is injected as a string, so inline images cannot be tagged at the JSX
// call site. Setting these after attribute sanitization keeps them out of the allowlist decision;
// the hook only adds loading hints, so it cannot widen what DOMPurify lets through.
DOMPurify.addHook('afterSanitizeAttributes', (element) => {
  if (element.nodeName === 'IMG') {
    element.setAttribute('loading', 'lazy');
    element.setAttribute('decoding', 'async');
  }
});

/** Sanitize the backend's rendered note HTML. Keeps `syllepsis:` note links, which the read-mode
 * click router opens in-app. */
export function sanitizeNoteHtml(dirty: string): string {
  return DOMPurify.sanitize(dirty, NOTE_CONFIG);
}

/** Sanitize untrusted plugin output (code blocks, SVG, etc.). Uses DOMPurify's default URI
 * allowlist: a plugin has no reason to emit in-app `syllepsis:` navigation links. */
export function sanitizePluginHtml(dirty: string): string {
  return DOMPurify.sanitize(dirty, SHARED_CONFIG);
}
