import { describe, expect, it } from 'vitest';
import { highlightSegments } from './passageHighlightSegments';

const encoder = new TextEncoder();

/** The byte range of `passage` inside `body`. */
function byteRangeOf(body: string, passage: string) {
  const charStart = body.indexOf(passage);
  const byteStart = encoder.encode(body.slice(0, charStart)).length;
  return { byte_start: byteStart, byte_end: byteStart + encoder.encode(passage).length };
}

describe('highlightSegments', () => {
  it('marks byte ranges after multi-byte text at the right characters', () => {
    const body = 'Café ☕ intro.\n\nThe shared paragraph.\n\nOutro 🎉 end.';
    const segments = highlightSegments(body, [{ range: byteRangeOf(body, 'The shared paragraph.') }]);
    expect(segments.filter((segment) => segment.isMatch).map((segment) => segment.text))
      .toEqual(['The shared paragraph.']);
    expect(segments.map((segment) => segment.text).join('')).toBe(body);
  });

  it('merges overlapping passages and skips a range whose text no longer matches', () => {
    const body = 'alpha beta gamma delta';
    const segments = highlightSegments(body, [
      { range: byteRangeOf(body, 'alpha beta') },
      { range: byteRangeOf(body, 'beta gamma') },
      { range: byteRangeOf(body, 'delta'), expectedText: 'DELTA' },
    ]);
    expect(segments).toEqual([
      { text: 'alpha beta gamma', isMatch: true },
      { text: ' delta', isMatch: false },
    ]);
  });

  it('skips a range that is out of bounds or splits a character', () => {
    const body = '☕ coffee';
    expect(highlightSegments(body, [
      { range: { byte_start: 1, byte_end: 5 } },
      { range: { byte_start: 3, byte_end: 400 } },
    ])).toEqual([{ text: body, isMatch: false }]);
  });
});
