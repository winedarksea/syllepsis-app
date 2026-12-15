// Lexical's LINK transformer with link text that round-trips. Lexical exports a link's text bare
// and imports `[text](url)` by counting brackets without regard to backslashes, so a title such
// as "Plan]" saved as `[Plan]](…)`, which neither Lexical nor CommonMark (Read mode, core, the
// publisher) reads back as a link. Titles land in link text routinely now (`@note`, ⌘K, Copy
// link), so here every bracket in link text is backslash-escaped on export
// (noteMarkdownEscaping). So is every backtick: Lexical reads links before code spans, CommonMark
// the other way round, so one in a title could pair with a later one and swallow the link. Import
// accepts those escapes, plus one level of balanced bare brackets as older exports wrote them, and
// its unescaping then drops the backslashes.

import { LINK, type TextMatchTransformer } from '@lexical/markdown';
import { $createLinkNode, $isLinkNode } from '@lexical/link';
import { $createTextNode, $findMatchingParent } from 'lexical';

/** Characters escaped in link text on export, so the text cannot close, open or swallow a link. */
export const LINK_TEXT_ESCAPED_CHARACTERS: ReadonlySet<string> = new Set(['[', ']', '`']);

/** One unit of link text: an escaped character, a non-bracket, or a balanced `[…]` pair. */
const LINK_TEXT_UNIT = String.raw`(?:\\.|[^\\\[\]]|\[(?:\\.|[^\\\[\]])*\])`;
/** `(url)` or `(url "title")`, as Lexical's LINK pattern has it. */
const LINK_DESTINATION = String.raw`\((?:([^()\s]+)(?:\s"((?:[^"]*\\")*[^"]*)"\s*)?)\)`;
const LINK_PATTERN_SOURCE = String.raw`\[(${LINK_TEXT_UNIT}+)\]${LINK_DESTINATION}`;
/** CommonMark backslash escapes and numeric references, as Lexical's import unescapes them. */
const MARKDOWN_BACKSLASH_ESCAPE = /\\([!-/:-@[-`{-~])/g;
const NUMERIC_CHARACTER_REFERENCE = /&#(\d+);/g;

function unescapeMarkdownText(value: string): string {
  return value
    .replace(MARKDOWN_BACKSLASH_ESCAPE, '$1')
    .replace(NUMERIC_CHARACTER_REFERENCE, (_, codePoint: string) => String.fromCodePoint(Number(codePoint)));
}

export const NOTE_LINK_TRANSFORMER: TextMatchTransformer = {
  ...LINK,
  importRegExp: new RegExp(LINK_PATTERN_SOURCE),
  regExp: new RegExp(`${LINK_PATTERN_SOURCE}$`),
  replace: (textNode, match) => {
    // A link inside a link is text (CommonMark).
    if ($findMatchingParent(textNode, $isLinkNode)) return;
    const [, linkText, rawUrl, rawTitle] = match;
    const linkNode = $createLinkNode(unescapeMarkdownText(rawUrl), {
      title: rawTitle != null ? unescapeMarkdownText(rawTitle) : undefined,
    });
    // Left escaped: import unescapes the returned node after running inline transformers on it.
    const linkTextNode = $createTextNode(linkText);
    linkTextNode.setFormat(textNode.getFormat());
    linkNode.append(linkTextNode);
    textNode.replace(linkNode);
    return linkTextNode;
  },
};
