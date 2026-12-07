// Protection of text against Lexical's markdown import unescaping. Import runs `unescapeText` on
// text nodes: a backslash before any ASCII punctuation is dropped and `&#NN;` becomes its
// character. So text holding `\[` or `&#32;` must be written as `\\[` and `&#38;#32;`, or it
// changes on every save. A backslash before a letter, a space or the end of the line is never
// eaten and stays single, so `C:\path` is written as typed.
//
// How often a node is unescaped depends on where it sits in the line: once for most text, twice
// for some nodes Lexical splits around formatting (the text before the first `**bold**`), and not
// at all for inline code except at the start of a line. So the protection level (how many times
// the text is protected) is chosen per text node by noteMarkdownEscaping.

import { $isLineBreakNode } from 'lexical';
import type { TextNode } from 'lexical';

/** The characters Lexical's import `unescapeText` strips a preceding backslash from. */
const BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION = /[!-/:-@[-`{-~]/;
/** Import decodes these numeric character references, so a literal one needs its `&` encoded. */
const NUMERIC_CHARACTER_REFERENCE_AT_START = /^&#\d+;/;
const ENCODED_AMPERSAND = '&#38;';

/** True when protecting `text` changes it, i.e. import could alter it. */
export function textNeedsProtection(text: string): boolean {
  return text.includes('\\') || /&#\d+;/.test(text);
}

/**
 * One level of protection: text that one `unescapeText` pass turns back into `text`.
 * `escapeSpecialCharacter` picks characters to backslash-escape as markup (`*` and the like); an
 * escaped character's preceding backslashes are doubled first, so the escape stays odd.
 * `endIsLineEnd` says whether only the end of the line follows the text, where a trailing
 * backslash cannot escape anything; elsewhere (closing tags, a link) it is doubled.
 */
function protectOnce(
  text: string,
  endIsLineEnd: boolean,
  escapeSpecialCharacter: (character: string) => boolean,
): string {
  let protectedText = '';
  for (let index = 0; index < text.length; index++) {
    const character = text[index];
    if (character === '\\') {
      const nextCharacter = text[index + 1];
      const importWouldEatBackslash = nextCharacter === undefined
        ? !endIsLineEnd
        : BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION.test(nextCharacter);
      protectedText += importWouldEatBackslash ? '\\\\' : '\\';
    } else if (character === '&' && NUMERIC_CHARACTER_REFERENCE_AT_START.test(text.slice(index))) {
      protectedText += ENCODED_AMPERSAND;
    } else {
      if (escapeSpecialCharacter(character)) protectedText += '\\';
      protectedText += character;
    }
  }
  return protectedText;
}

/**
 * `text` protected against `protectionLevel` unescape passes, with the chosen markup characters
 * escaped in the final string (which is what Lexical's delimiter scanner sees). Level 0 leaves
 * backslashes and `&` as they are, as Lexical's own export does.
 */
export function protectTextForImport(
  text: string,
  protectionLevel: number,
  endIsLineEnd: boolean,
  escapeSpecialCharacter: (character: string) => boolean = () => false,
): string {
  if (protectionLevel === 0) {
    let escapedText = '';
    for (const character of text) escapedText += (escapeSpecialCharacter(character) ? '\\' : '') + character;
    return escapedText;
  }
  let protectedText = text;
  for (let level = 1; level < protectionLevel; level++) protectedText = protectOnce(protectedText, endIsLineEnd, () => false);
  return protectOnce(protectedText, endIsLineEnd, escapeSpecialCharacter);
}

/** True when nothing but the end of a line follows `node` in the export. Must run in a read. */
export function isFollowedByLineEnd(node: TextNode): boolean {
  const nextSibling = node.getNextSibling();
  if (nextSibling !== null) return $isLineBreakNode(nextSibling);
  const parent = node.getParent();
  return parent !== null && !parent.isInline();
}
