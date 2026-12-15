// Note links: the TypeScript mirror of `crates/syllepsis-core/src/note_links/{url,heading_slug}.rs`.
// Links are stored as `[Title](syllepsis://note/<id>#<heading-slug>)`; the rules (URL shape, link
// text escaping, heading slug) are defined on the Rust side and both sides are tested against
// noteLinkTestVectors.json, so change all three together.

/** Scheme and host every note link starts with. */
export const NOTE_LINK_URL_PREFIX = 'syllepsis://note/';

/** The slug of a heading whose text yields no slug words (e.g. `## ???`). */
export const EMPTY_HEADING_SLUG = 'section';

/** Slugs are cut at a word boundary to stay within this many characters (`SLUG_MAX_LEN`). */
const SLUG_MAX_CHARS = 32;

const SLUG_STOPWORDS = new Set([
  'a', 'an', 'and', 'are', 'as', 'at', 'be', 'but', 'by', 'for', 'if', 'in', 'into', 'is', 'it',
  'of', 'on', 'or', 'the', 'to', 'with',
]);

/** Accented Latin letters folded to ASCII (`ascii_fold`); any other non-ASCII char separates words. */
const ASCII_FOLDS: Record<string, string> = {
  à: 'a', á: 'a', â: 'a', ã: 'a', ä: 'a', å: 'a', ā: 'a',
  ç: 'c', ć: 'c', č: 'c',
  è: 'e', é: 'e', ê: 'e', ë: 'e', ē: 'e', ę: 'e',
  ì: 'i', í: 'i', î: 'i', ï: 'i', ī: 'i',
  ñ: 'n', ń: 'n',
  ò: 'o', ó: 'o', ô: 'o', õ: 'o', ö: 'o', ø: 'o', ō: 'o',
  ù: 'u', ú: 'u', û: 'u', ü: 'u', ū: 'u',
  ý: 'y', ÿ: 'y',
  ß: 'ss', æ: 'ae', œ: 'oe',
};

const ASCII_ALPHANUMERIC_RUN = /[A-Za-z0-9]+/g;

export interface ParsedNoteLink {
  /** The id as written (its slug may be stale; resolution keys on the ulid tail). */
  noteRef: string;
  headingSlug: string | null;
}

/** `syllepsis://note/<noteId>`, plus `#<headingSlug>` when a non-empty slug is given. */
export function buildNoteLinkUrl(noteId: string, headingSlug?: string | null): string {
  return headingSlug ? `${NOTE_LINK_URL_PREFIX}${noteId}#${headingSlug}` : `${NOTE_LINK_URL_PREFIX}${noteId}`;
}

/** Split a link destination into note id and heading slug; null for anything that is not a note
 * link, including `syllepsis://note/` with no id. */
export function parseNoteLinkUrl(destination: string): ParsedNoteLink | null {
  if (!destination.startsWith(NOTE_LINK_URL_PREFIX)) return null;
  const rest = destination.slice(NOTE_LINK_URL_PREFIX.length);
  const hashIndex = rest.indexOf('#');
  const noteRef = hashIndex === -1 ? rest : rest.slice(0, hashIndex);
  if (!noteRef) return null;
  return { noteRef, headingSlug: hashIndex === -1 ? null : rest.slice(hashIndex + 1) };
}

/** The ulid tail of a note-id-shaped string: link resolution keys on this, never the slug. */
export function ulidTail(noteRef: string): string {
  return noteRef.slice(noteRef.lastIndexOf('-') + 1);
}

/**
 * Link text safe inside `[...]`: whitespace runs flattened to one space, `\`, `[`, `]` and the
 * backtick escaped. A bare backtick pairs with a later one on the line into a code span, which
 * CommonMark reads before links, so the link would be lost. Rust's `escape_note_link_text` leaves
 * backticks bare as yet, so that case is tested here and not in the shared vectors.
 */
export function escapeNoteLinkText(linkText: string): string {
  return linkText.split(/\s+/).filter(Boolean).join(' ').replace(/[[\]\\`]/g, (character) => `\\${character}`);
}

/** `[<linkText>](syllepsis://note/<noteId>[#<headingSlug>])` with the text escaped. */
export function noteLinkMarkdown(linkText: string, noteId: string, headingSlug?: string | null): string {
  return `[${escapeNoteLinkText(linkText)}](${markdownLinkDestination(buildNoteLinkUrl(noteId, headingSlug))})`;
}

/** Ids may hold spaces or parentheses (hand-written ids), which end a bare destination early. */
function markdownLinkDestination(url: string): string {
  if (!/[\s()<>]/.test(url)) return url;
  return `<${url.replace(/[<>\\]/g, (character) => `\\${character}`)}>`;
}

function asciiFold(text: string): string {
  let folded = '';
  for (const character of text) {
    const fold = ASCII_FOLDS[character];
    if (fold !== undefined) folded += fold;
    else if (character.charCodeAt(0) < 0x80) folded += character;
    else folded += ' ';
  }
  return folded;
}

/** `slugify` in `crates/syllepsis-core/src/id.rs`: fold, lowercase, drop stopwords, kebab-case,
 * cut at a word boundary within SLUG_MAX_CHARS (a longer first word is hard-cut). */
function slugify(text: string): string {
  const words = (asciiFold(text).match(ASCII_ALPHANUMERIC_RUN) ?? []).map((word) => word.toLowerCase());
  if (words.length === 0) return '';
  const keptWords = words.filter((word) => !SLUG_STOPWORDS.has(word));
  const sourceWords = keptWords.length > 0 ? keptWords : words;
  let slug = '';
  for (const word of sourceWords) {
    const candidateLength = slug ? slug.length + 1 + word.length : word.length;
    if (candidateLength > SLUG_MAX_CHARS) break;
    slug = slug ? `${slug}-${word}` : word;
  }
  return slug || words[0].slice(0, SLUG_MAX_CHARS);
}

/** The base slug of one heading's text (rule steps 1 and 2). */
export function headingSlug(headingText: string): string {
  return slugify(headingText) || EMPTY_HEADING_SLUG;
}

/** Each heading of one note, in document order, its unique slug: the n-th repeat (n >= 2) of a
 * base slug becomes `<base>-<n>` (rule step 3). */
export function uniqueHeadingSlugs(headingTexts: readonly string[]): string[] {
  const occurrencesByBaseSlug = new Map<string, number>();
  return headingTexts.map((headingText) => {
    const base = headingSlug(headingText);
    const occurrence = (occurrencesByBaseSlug.get(base) ?? 0) + 1;
    occurrencesByBaseSlug.set(base, occurrence);
    return occurrence === 1 ? base : `${base}-${occurrence}`;
  });
}
