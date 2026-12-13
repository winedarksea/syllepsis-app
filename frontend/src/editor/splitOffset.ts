// Core splits a note at a UTF-8 byte offset into the stored body; the editor works in UTF-16
// string indices. Converting here keeps the dialog's preview and the saved halves identical on
// non-ASCII text (accents, emoji), where the two units differ.

const utf8Encoder = new TextEncoder();

/** Move `index` back off the low half of a surrogate pair so it never splits an emoji. */
export function snapToCodePointBoundary(text: string, index: number): number {
  const clamped = Math.max(0, Math.min(text.length, index));
  if (clamped > 0 && clamped < text.length) {
    const before = text.charCodeAt(clamped - 1);
    const after = text.charCodeAt(clamped);
    const splitsSurrogatePair = before >= 0xd800 && before <= 0xdbff && after >= 0xdc00 && after <= 0xdfff;
    if (splitsSurrogatePair) return clamped - 1;
  }
  return clamped;
}

/** The UTF-8 byte offset of UTF-16 index `index` (snapped to a code point boundary) in `text`. */
export function utf16IndexToUtf8ByteOffset(text: string, index: number): number {
  return utf8Encoder.encode(text.slice(0, snapToCodePointBoundary(text, index))).length;
}

/** The UTF-16 index of UTF-8 byte offset `byteOffset` in `text` (core's heading and range offsets). */
export function utf8ByteOffsetToUtf16Index(text: string, byteOffset: number): number {
  let bytesSoFar = 0;
  let index = 0;
  while (index < text.length && bytesSoFar < byteOffset) {
    const codePoint = text.codePointAt(index) ?? 0;
    bytesSoFar += utf8Encoder.encode(String.fromCodePoint(codePoint)).length;
    index += codePoint > 0xffff ? 2 : 1;
  }
  return index;
}

/** How much text (UTF-16 units) on each side of a split point is sent for core to check: enough
 *  that a body edited after the split point was chosen almost never still matches, small enough
 *  to send cheaply on every split. */
export const SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS = 80;

/** What core needs to split `body` at UTF-16 index `index`: the UTF-8 offset, plus the text just
 *  before and after it that the stored body must still hold there (else core refuses). */
export interface SplitPointWithExpectedText {
  splitAtUtf8Byte: number;
  expectedTextBeforeSplit: string;
  expectedTextAfterSplit: string;
}

export function splitPointWithExpectedText(body: string, index: number): SplitPointWithExpectedText {
  const splitIndex = snapToCodePointBoundary(body, index);
  const beforeStart = snapToCodePointBoundary(body, splitIndex - SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS);
  // Snapping moves an index back, so the after-window can only shrink and never cut a pair.
  const afterEnd = snapToCodePointBoundary(body, splitIndex + SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS);
  return {
    splitAtUtf8Byte: utf16IndexToUtf8ByteOffset(body, splitIndex),
    expectedTextBeforeSplit: body.slice(beforeStart, splitIndex),
    expectedTextAfterSplit: body.slice(splitIndex, afterEnd),
  };
}
