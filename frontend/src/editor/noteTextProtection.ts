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
const NUMERIC_CHARACTER_REFERENCE = /&#\d+;/y;
const ENCODED_AMPERSAND = '&#38;';

function numericCharacterReferenceAt(text: string, index: number): boolean {
  NUMERIC_CHARACTER_REFERENCE.lastIndex = index;
  return NUMERIC_CHARACTER_REFERENCE.test(text);
}

/** True when protecting `text` changes it, i.e. import could alter it. */
export function textNeedsProtection(text: string): boolean {
  return text.includes('\\') || /&#\d+;/.test(text);
}

/** One character of the text being protected, and whether the final pass backslash-escapes it as
 *  markup. Earlier passes expand units (a backslash becomes two) but keep each flag on the
 *  character it was set for, so escape choices made on the original text survive every level. */
interface ProtectionUnit {
  character: string;
  escapeAsMarkup: boolean;
}

/**
 * One level of protection: units that one `unescapeText` pass turns back into `units`. In the
 * final pass a flagged character gets a backslash; its preceding backslashes are doubled already
 * (they precede punctuation), so the escape stays odd. `endIsLineEnd` says whether only the end of
 * the line follows the text, where a trailing backslash cannot escape anything; elsewhere (closing
 * tags, a link) it is doubled.
 */
function protectOnce(units: ProtectionUnit[], endIsLineEnd: boolean, isFinalPass: boolean): ProtectionUnit[] {
  const protectedUnits: ProtectionUnit[] = [];
  const plain = (character: string): ProtectionUnit => ({ character, escapeAsMarkup: false });
  // Units hold one UTF-16 code unit each, so indexes into this string are unit indexes.
  const unitText = units.map((unit) => unit.character).join('');
  for (let index = 0; index < units.length; index++) {
    const unit = units[index];
    if (unit.character === '\\') {
      const nextUnit = units[index + 1];
      const importWouldEatBackslash = nextUnit === undefined
        ? !endIsLineEnd
        : BACKSLASH_ESCAPABLE_ASCII_PUNCTUATION.test(nextUnit.character);
      protectedUnits.push(unit);
      if (importWouldEatBackslash) protectedUnits.push(plain('\\'));
    } else if (unit.character === '&' && numericCharacterReferenceAt(unitText, index)) {
      protectedUnits.push(...[...ENCODED_AMPERSAND].map(plain));
    } else if (isFinalPass && unit.escapeAsMarkup) {
      protectedUnits.push(plain('\\'), plain(unit.character));
    } else {
      protectedUnits.push(unit);
    }
  }
  return protectedUnits;
}

/**
 * `text` protected against `protectionLevel` unescape passes, with the characters chosen by
 * `escapeAsMarkup` (given each character and its index in `text`) backslash-escaped in the final
 * string, which is what Lexical's delimiter and block scanners see. Level 0 leaves backslashes and
 * `&` as they are, as Lexical's own export does.
 */
export function protectTextForImport(
  text: string,
  protectionLevel: number,
  endIsLineEnd: boolean,
  escapeAsMarkup: (character: string, index: number) => boolean = () => false,
): string {
  if (protectionLevel === 0) {
    let escapedText = '';
    for (let index = 0; index < text.length; index++) {
      escapedText += (escapeAsMarkup(text[index], index) ? '\\' : '') + text[index];
    }
    return escapedText;
  }
  let units: ProtectionUnit[] = text.split('').map((character, index) => ({ character, escapeAsMarkup: escapeAsMarkup(character, index) }));
  for (let level = 1; level <= protectionLevel; level++) units = protectOnce(units, endIsLineEnd, level === protectionLevel);
  return units.map((unit) => unit.character).join('');
}

/** True when nothing but the end of a line follows `node` in the export. Must run in a read. */
export function isFollowedByLineEnd(node: TextNode): boolean {
  const nextSibling = node.getNextSibling();
  if (nextSibling !== null) return $isLineBreakNode(nextSibling);
  const parent = node.getParent();
  return parent !== null && !parent.isInline();
}
