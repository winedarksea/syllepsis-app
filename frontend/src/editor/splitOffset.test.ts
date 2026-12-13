import { describe, expect, it } from 'vitest';
import {
  SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS, snapToCodePointBoundary, splitPointWithExpectedText, utf16IndexToUtf8ByteOffset,
  utf8ByteOffsetToUtf16Index,
} from './splitOffset';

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

describe('splitPointWithExpectedText', () => {
  it('sends a bounded stretch of text on each side of the split point', () => {
    const before = 'b'.repeat(SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS + 5);
    const after = 'a'.repeat(SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS + 5);
    const splitPoint = splitPointWithExpectedText(before + after, before.length);
    expect(splitPoint.splitAtUtf8Byte).toBe(before.length);
    expect(splitPoint.expectedTextBeforeSplit).toBe('b'.repeat(SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS));
    expect(splitPoint.expectedTextAfterSplit).toBe('a'.repeat(SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS));
  });

  it('never cuts a surrogate pair at a window edge', () => {
    const body = `😀${'x'.repeat(SPLIT_POINT_GUARD_CONTEXT_UTF16_UNITS - 1)}|tail`;
    const splitPoint = splitPointWithExpectedText(body, body.indexOf('|'));
    expect(splitPoint.expectedTextBeforeSplit.startsWith('😀')).toBe(true);
    expect(splitPoint.expectedTextAfterSplit).toBe('|tail');
  });
});
