import { describe, expect, it } from 'vitest';
import {
  EXCERPT_CONTEXT_CHARACTERS, MAX_EXCERPTS_PER_SIDE, OPENING_EXCERPT_CHARACTERS, sideExcerpts,
} from './duplicateExcerpts';
import type { HighlightedPassage } from './passageHighlightSegments';

const encoder = new TextEncoder();

/** A passage over the `occurrence`-th appearance of `text` in `body`. */
function passageOf(body: string, text: string, occurrence = 0): HighlightedPassage {
  let charStart = -1;
  for (let seen = 0; seen <= occurrence; seen += 1) charStart = body.indexOf(text, charStart + 1);
  const byteStart = encoder.encode(body.slice(0, charStart)).length;
  return { range: { byte_start: byteStart, byte_end: byteStart + encoder.encode(text).length } };
}

const excerptText = (segments: { text: string }[]) => segments.map((segment) => segment.text).join('');
const filler = (words: number) => Array.from({ length: words }, (_, index) => `word${index}`).join(' ');

describe('sideExcerpts', () => {
  it('keeps a matched passage with whole words of context on both sides, marked as cut', () => {
    const body = `${filler(80)} SHARED PASSAGE ${filler(80)}`;
    const { excerpts, showsMatches } = sideExcerpts(body, [passageOf(body, 'SHARED PASSAGE')]);
    expect(showsMatches).toBe(true);
    expect(excerpts).toHaveLength(1);
    const [excerpt] = excerpts;
    expect(excerpt.startsMidBody && excerpt.endsMidBody).toBe(true);
    expect(excerpt.segments.filter((segment) => segment.isMatch).map((segment) => segment.text)).toEqual(['SHARED PASSAGE']);
    const text = excerptText(excerpt.segments);
    expect(text.length).toBeLessThanOrEqual('SHARED PASSAGE'.length + 2 * EXCERPT_CONTEXT_CHARACTERS);
    expect(text.startsWith('word')).toBe(true);
    expect(body).toContain(text);
  });

  it('merges nearby passages into one excerpt and counts the ones past the limit', () => {
    const parts = Array.from({ length: MAX_EXCERPTS_PER_SIDE + 2 }, (_, index) => `MATCH${index}`);
    const body = parts.join(` ${filler(60)} `);
    const passages = parts.map((part) => passageOf(body, part));
    const { excerpts, omittedMatchCount } = sideExcerpts(body, passages);
    expect(excerpts).toHaveLength(MAX_EXCERPTS_PER_SIDE);
    expect(omittedMatchCount).toBe(2);

    const close = 'ALPHA and BETA';
    const merged = sideExcerpts(close, [passageOf(close, 'ALPHA'), passageOf(close, 'BETA')]);
    expect(merged.excerpts).toHaveLength(1);
    expect(excerptText(merged.excerpts[0].segments)).toBe(close);
    expect(merged.excerpts[0].startsMidBody || merged.excerpts[0].endsMidBody).toBe(false);
  });

  it('shows the opening, labelled as such, when no passage resolves', () => {
    const body = filler(200);
    const stale = { range: { byte_start: body.length + 10, byte_end: body.length + 20 } };
    const { excerpts, showsMatches } = sideExcerpts(body, [stale]);
    expect(showsMatches).toBe(false);
    const text = excerptText(excerpts[0].segments);
    expect(text.length).toBeLessThanOrEqual(OPENING_EXCERPT_CHARACTERS);
    expect(body.startsWith(text)).toBe(true);
    expect(excerpts[0].endsMidBody).toBe(true);
  });

  it('has nothing to show for an empty body', () => {
    expect(sideExcerpts('  \n', []).excerpts).toEqual([]);
  });

  describe('with no whitespace to snap to (CJK and emoji)', () => {
    // Each emoji is two UTF-16 code units. The single CJK character before the match shifts the
    // parity, so the raw context cut (120 units before the match) lands on an emoji's low surrogate.
    const EMOJI_RUN_LENGTH = 100;
    const emojiRun = '😀'.repeat(EMOJI_RUN_LENGTH);
    const body = `${emojiRun}漢MATCH漢${emojiRun}`;
    const LONE_SURROGATE_PATTERN = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/;

    it('keeps excerpt cuts on code point boundaries on both sides of the match', () => {
      const { excerpts, showsMatches } = sideExcerpts(body, [passageOf(body, 'MATCH')]);
      expect(showsMatches).toBe(true);
      const [excerpt] = excerpts;
      expect(excerpt.startsMidBody && excerpt.endsMidBody).toBe(true);
      const text = excerptText(excerpt.segments);
      expect(LONE_SURROGATE_PATTERN.test(text)).toBe(false);
      expect(text).toContain('MATCH');
      expect(body).toContain(text);
    });

    it('keeps the opening cut on a code point boundary when nothing matched', () => {
      const openingBody = `漢${'😀'.repeat(EMOJI_RUN_LENGTH)}`;
      const { excerpts, showsMatches } = sideExcerpts(openingBody, []);
      expect(showsMatches).toBe(false);
      const text = excerptText(excerpts[0].segments);
      expect(LONE_SURROGATE_PATTERN.test(text)).toBe(false);
      expect(openingBody.startsWith(text)).toBe(true);
    });
  });
});
