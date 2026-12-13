// The notes a body links to, for the rail's "Links to" list: every `syllepsis://note/<id>` link
// (inline, `<autolink>` or reference-style) and every legacy `@<id>` mention, once per target, in
// document order. Mirrors core's note_links::outgoing (which feeds backlinks) by reading the same
// CommonMark structure: targets are keyed on the id's ulid tail, as link resolution is, so a link
// written before the target's rename still names it; code (fenced or indented blocks, inline
// spans) and HTML are never links; image alt and link text never hold mentions; a mention counts
// only when its token ends in a valid ulid, so `@alice` is a person, not a note. Unlike core, a
// link whose id is malformed is still listed: it is plainly meant as a note link, and listing it
// lets the writer find it (opening it says the note does not exist) instead of it silently
// vanishing.

import type { Token, Tokens } from 'marked';
import { parseNoteLinkUrl, ulidTail } from '../../lib/noteLinks';
import { childTokens, decodeHtmlEntities, lexNoteMarkdown, visibleInlineText } from './railMarkdownTokens';

export interface NoteOutgoingLink {
  /** The id as written; opening it resolves through `resolve_note_link`. */
  noteRef: string;
  /** Lowercase ulid tail: the identity of the target (for a malformed link id, its last segment). */
  targetUlid: string;
  /** The link's text, or null for a legacy mention (which shows the target's title instead). */
  linkText: string | null;
  headingSlug: string | null;
}

/** Core's REFERENCE_RE: `@` after whitespace or at the start of a text run. */
const LEGACY_MENTION = /(^|\s)@([A-Za-z0-9][\w-]*)/g;
/** Lowercase Crockford ulid; the first character caps the 128-bit value (core's is_valid_ulid). */
const LOWERCASE_ULID = /^[0-7][0-9a-hjkmnp-tv-z]{25}$/;
/** Token types that are never prose: no link or mention inside them counts. */
const NON_PROSE_TOKEN_TYPES: ReadonlySet<string> = new Set(['code', 'codespan', 'html', 'image', 'def']);

/** The lowercase ulid a reference names, or null when it names no note. */
export function noteReferenceUlid(noteRef: string): string | null {
  const lowercaseUlid = ulidTail(noteRef).toLowerCase();
  return LOWERCASE_ULID.test(lowercaseUlid) ? lowercaseUlid : null;
}

/** Each note `markdown` links to, once per target ulid, in the order they first appear. */
export function noteOutgoingLinks(markdown: string): NoteOutgoingLink[] {
  const linksByUlid = new Map<string, NoteOutgoingLink>();
  const record = (link: NoteOutgoingLink) => {
    if (!linksByUlid.has(link.targetUlid)) linksByUlid.set(link.targetUlid, link);
  };
  const recordMentions = (proseText: string) => {
    for (const match of proseText.matchAll(LEGACY_MENTION)) {
      const noteRef = match[2];
      const targetUlid = noteReferenceUlid(noteRef);
      if (targetUlid) record({ noteRef, targetUlid, linkText: null, headingSlug: null });
    }
  };

  const visit = (tokens: readonly Token[]) => {
    // Adjacent text runs are read as one, as core merges its text events, so a mention split by
    // the lexer at an escape still reads whole.
    let pendingProseText = '';
    for (const token of tokens) {
      if (token.type === 'text' && !('tokens' in token && Array.isArray(token.tokens))) {
        pendingProseText += decodeHtmlEntities((token as Tokens.Text).text);
        continue;
      }
      if (token.type === 'escape') {
        pendingProseText += (token as Tokens.Escape).text;
        continue;
      }
      recordMentions(pendingProseText);
      pendingProseText = '';
      if (NON_PROSE_TOKEN_TYPES.has(token.type)) continue;
      if (token.type === 'link') {
        const link = token as Tokens.Link;
        const parsed = parseNoteLinkUrl(link.href);
        if (parsed) {
          const targetUlid = noteReferenceUlid(parsed.noteRef) ?? ulidTail(parsed.noteRef).toLowerCase();
          const linkText = visibleInlineText(link.tokens).trim();
          record({ noteRef: parsed.noteRef, targetUlid, linkText: linkText || null, headingSlug: parsed.headingSlug });
        }
        // A link cannot hold a link, so its text holds no mentions.
        continue;
      }
      visit(childTokens(token));
    }
    recordMentions(pendingProseText);
  };
  visit(lexNoteMarkdown(markdown));
  return Array.from(linksByUlid.values());
}
