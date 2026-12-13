// The notes a body links to, for the rail's "Links to" list: every `syllepsis://note/<id>` link
// and every legacy `@<id>` mention, once per target. Mirrors core's note_links::outgoing (which
// feeds backlinks) closely enough for a list: targets are keyed on the id's ulid tail, as link
// resolution is, so a link written before the target's rename still names it; code (fenced blocks
// and inline spans) is never a link; a mention counts only when its token ends in a valid ulid, so
// `@alice` is a person, not a note. Unlike core, a link whose id is malformed is still listed: it
// is plainly meant as a note link, and listing it lets the writer find it (opening it says the
// note does not exist) instead of it silently vanishing.

import { parseNoteLinkUrl, ulidTail } from '../../lib/noteLinks';

export interface NoteOutgoingLink {
  /** The id as written; opening it resolves through `resolve_note_link`. */
  noteRef: string;
  /** Lowercase ulid tail: the identity of the target (for a malformed link id, its last segment). */
  targetUlid: string;
  /** The link's text, or null for a legacy mention (which shows the target's title instead). */
  linkText: string | null;
  headingSlug: string | null;
}

const FENCE_LINE = /^ {0,3}(`{3,}|~{3,})/;
const INLINE_CODE_SPAN = /(`+)[\s\S]*?\1/g;
/** `[text](destination)`, the destination bare or in `<…>`; images are excluded by the caller. */
const MARKDOWN_LINK = /(!?)\[((?:\\.|[^\]\\])*)\]\(\s*(<[^>]*>|[^\s()]+)[^)]*\)/g;
/** Core's REFERENCE_RE: `@` after whitespace or at the start of a line. */
const LEGACY_MENTION = /(^|\s)@([A-Za-z0-9][\w-]*)/g;
/** Lowercase Crockford ulid; the first character caps the 128-bit value (core's is_valid_ulid). */
const LOWERCASE_ULID = /^[0-7][0-9a-hjkmnp-tv-z]{25}$/;
const ESCAPED_LINK_TEXT_CHARACTER = /\\([[\]\\])/g;

/** The lowercase ulid a reference names, or null when it names no note. */
export function noteReferenceUlid(noteRef: string): string | null {
  const lowercaseUlid = ulidTail(noteRef).toLowerCase();
  return LOWERCASE_ULID.test(lowercaseUlid) ? lowercaseUlid : null;
}

/** `markdown` with fenced code blocks and inline code spans blanked out. */
function proseOnly(markdown: string): string {
  const proseLines: string[] = [];
  let openFence: { character: string; length: number } | null = null;
  for (const line of markdown.split(/\r?\n/)) {
    const fence = FENCE_LINE.exec(line);
    if (openFence) {
      if (fence && fence[1][0] === openFence.character && fence[1].length >= openFence.length
        && line.trim() === fence[1]) {
        openFence = null;
      }
      proseLines.push('');
      continue;
    }
    if (fence) {
      openFence = { character: fence[1][0], length: fence[1].length };
      proseLines.push('');
      continue;
    }
    proseLines.push(line);
  }
  return proseLines.join('\n').replace(INLINE_CODE_SPAN, '');
}

/** Each note `markdown` links to, once per target ulid: links in order, then mentions in order. */
export function noteOutgoingLinks(markdown: string): NoteOutgoingLink[] {
  const prose = proseOnly(markdown);
  const linksByUlid = new Map<string, NoteOutgoingLink>();
  const record = (link: NoteOutgoingLink) => {
    if (!linksByUlid.has(link.targetUlid)) linksByUlid.set(link.targetUlid, link);
  };

  for (const match of prose.matchAll(MARKDOWN_LINK)) {
    const [, imageMarker, rawText, rawDestination] = match;
    if (imageMarker) continue;
    const destination = rawDestination.startsWith('<') ? rawDestination.slice(1, -1) : rawDestination;
    const parsed = parseNoteLinkUrl(destination);
    if (!parsed) continue;
    const targetUlid = noteReferenceUlid(parsed.noteRef) ?? ulidTail(parsed.noteRef).toLowerCase();
    const linkText = rawText.replace(ESCAPED_LINK_TEXT_CHARACTER, '$1').trim();
    record({ noteRef: parsed.noteRef, targetUlid, linkText: linkText || null, headingSlug: parsed.headingSlug });
  }

  // Link text and destinations cannot hold mentions (a link cannot hold a link).
  const proseOutsideLinks = prose.replace(MARKDOWN_LINK, ' ');
  for (const match of proseOutsideLinks.matchAll(LEGACY_MENTION)) {
    const noteRef = match[2];
    const targetUlid = noteReferenceUlid(noteRef);
    if (targetUlid) record({ noteRef, targetUlid, linkText: null, headingSlug: null });
  }
  return Array.from(linksByUlid.values());
}
