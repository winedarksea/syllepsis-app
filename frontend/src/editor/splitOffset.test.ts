import { describe, expect, it } from 'vitest';
import { snapToCodePointBoundary, utf16IndexToUtf8ByteOffset, utf8ByteOffsetToUtf16Index } from './splitOffset';

describe('utf16IndexToUtf8ByteOffset', () => {
  it('matches the index on ASCII text', () => {
    expect(utf16IndexToUtf8ByteOffset('alpha beta', 5)).toBe(5);
  });

  it('counts multi-byte characters by their UTF-8 length', () => {
    // é is 1 UTF-16 unit / 2 bytes; ☕ is 1 unit / 3 bytes.
    expect(utf16IndexToUtf8ByteOffset('café ☕ tail', 'café ☕'.length)).toBe(new TextEncoder().encode('café ☕').length);
  });

  it('never cuts a surrogate pair in half', () => {
    const text = 'a😀b';
    expect(snapToCodePointBoundary(text, 2)).toBe(1);
    expect(utf16IndexToUtf8ByteOffset(text, 2)).toBe(1);
    expect(utf16IndexToUtf8ByteOffset(text, 3)).toBe(5);
  });

  it('clamps out-of-range indices to the text', () => {
    expect(utf16IndexToUtf8ByteOffset('héllo', 99)).toBe(6);
    expect(utf16IndexToUtf8ByteOffset('héllo', -3)).toBe(0);
  });
});

describe('utf8ByteOffsetToUtf16Index', () => {
  it('inverts utf16IndexToUtf8ByteOffset on accented text, emoji and surrogate pairs', () => {
    const text = 'café ☕ a😀b tail';
    for (let index = 0; index <= text.length; index += 1) {
      const snapped = snapToCodePointBoundary(text, index);
      expect(utf8ByteOffsetToUtf16Index(text, utf16IndexToUtf8ByteOffset(text, snapped))).toBe(snapped);
    }
  });
});
