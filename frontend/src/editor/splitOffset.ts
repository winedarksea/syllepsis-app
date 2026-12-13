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
