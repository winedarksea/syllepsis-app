import { beforeEach, describe, expect, it, vi } from 'vitest';
import { readRenderedFindText } from '../editor/renderedFindText';
import { renderMiniMarkdown as renderMarkdown } from '../test/miniMarkdownRenderer';
import { passageLocationOf } from '../test/passageLocationFixture';
import { passageFingerprint } from './passageFingerprint';
import {
  arriveAtSearchPassage, locateRenderedPassage, markdownWithPassageSentinels, passageRangeFromMarkedText, PASSAGE_END_SENTINEL, PASSAGE_START_SENTINEL, resolveSearchPassageRange,
} from './searchPassageRange';

const mocks = vi.hoisted(() => ({ renderNoteMarkdown: vi.fn() }));
vi.mock('./api', () => ({ api: { renderNoteMarkdown: mocks.renderNoteMarkdown } }));

function shown(markdown: string) {
  const container = document.createElement('div');
  container.innerHTML = renderMarkdown(markdown);
  return readRenderedFindText(container, markdown);
}

beforeEach(() => {
  mocks.renderNoteMarkdown.mockReset();
  mocks.renderNoteMarkdown.mockImplementation(async ({ markdown }: { markdown: string }) => renderMarkdown(markdown));
});

describe('passageFingerprint', () => {
  it('is FNV-1a 32 over UTF-8 bytes, matching core', () => {
    expect(passageFingerprint('')).toBe(0x811c9dc5);
    expect(passageFingerprint('a')).toBe(0xe40c292c);
    expect(passageFingerprint('foobar')).toBe(0xbf9cf968);
    expect(passageFingerprint('é')).not.toBe(passageFingerprint('e'));
  });
});

describe('resolveSearchPassageRange', () => {
  const BODY = 'Ölçüm one.\n\nThe pump failed at noon.';
  const PASSAGE = 'The pump failed at noon.';

  it('resolves byte offsets past multi-byte characters to string indexes', () => {
    expect(resolveSearchPassageRange(BODY, passageLocationOf(BODY, PASSAGE))?.text).toBe(PASSAGE);
  });

  it('refuses a range shifted by an edit before it, an edit inside it, or a split character', () => {
    const location = passageLocationOf(BODY, PASSAGE);
    expect(resolveSearchPassageRange(`Edited. ${BODY}`, location)).toBeNull();
    expect(resolveSearchPassageRange(BODY.replace('noon', 'dusk'), location)).toBeNull();
    expect(resolveSearchPassageRange(BODY, { range: { byte_start: 1, byte_end: 6 }, fingerprint: 0 })).toBeNull();
    expect(resolveSearchPassageRange(BODY, null)).toBeNull();
  });
});

describe('passageRangeFromMarkedText', () => {
  it('maps the sentinels to a range of the shown text', () => {
    const marked = `Lead. ${PASSAGE_START_SENTINEL}The pump${PASSAGE_END_SENTINEL} tail.`;
    expect(passageRangeFromMarkedText(marked, 'Lead. The pump tail.')).toEqual({ start: 6, end: 14 });
  });

  it('gives up when the sentinels changed the rendering, are missing or repeated', () => {
    const marked = `${PASSAGE_START_SENTINEL}Lead${PASSAGE_END_SENTINEL}`;
    expect(passageRangeFromMarkedText(marked, 'Lead!')).toBeNull();
    expect(passageRangeFromMarkedText(`${PASSAGE_START_SENTINEL}Lead`, 'Lead')).toBeNull();
    expect(passageRangeFromMarkedText(`${marked}${PASSAGE_END_SENTINEL}`, 'Lead')).toBeNull();
  });

  it('refuses a body that already holds a sentinel character', () => {
    const body = `Icon ${PASSAGE_START_SENTINEL} here.`;
    expect(markdownWithPassageSentinels(body, { start: 0, end: 4, text: 'Icon' })).toBeNull();
  });
});

describe('locateRenderedPassage', () => {
  it('finds a passage across blocks, markup and a removed comment in the rendered text', async () => {
    const body = '## Repairs\n\nThe first *valve* %%aside%%was replaced.\n\nThen the seals.\n\nUnrelated.';
    const passage = 'The first *valve* %%aside%%was replaced.\n\nThen the seals.';
    const rendered = shown(body);
    const located = await locateRenderedPassage(rendered, passageLocationOf(body, passage));
    expect(located && rendered.text.slice(located.start, located.end)).toBe('The first valve was replaced.\nThen the seals.');
    expect(located?.markdown).toBe(body);
  });

  it('is null when the marked render fails', async () => {
    mocks.renderNoteMarkdown.mockRejectedValueOnce(new Error('render failed'));
    const body = 'Only paragraph.';
    expect(await locateRenderedPassage(shown(body), passageLocationOf(body, body))).toBeNull();
  });
});

describe('arriveAtSearchPassage', () => {
  it('lands Find on the quote inside the located passage, not an identical earlier one', async () => {
    const body = '## Log\n\nLevel the bracket.\n\nLevel the bracket.';
    const landing = {
      quote: 'Level the bracket.', heading: 'Log', excerpt: 'Level the bracket.', findPattern: 'bracket',
      passageLocation: passageLocationOf(body, 'Level the bracket.', 1),
    };
    const arrival = await arriveAtSearchPassage(shown(body), landing);
    expect(arrival.findTarget).toEqual({ pattern: 'bracket', matchIndex: 1 });
    expect(arrival.passageHighlight).toMatchObject({ start: 'Log\nLevel the bracket.\n'.length });
  });

  it('falls back to the quote alone when the range no longer fits', async () => {
    const body = '## Log\n\nLevel the bracket.\n\nLevel the bracket.';
    const landing = {
      quote: 'Level the bracket.', heading: 'Log', excerpt: 'Level the bracket.', findPattern: 'bracket',
      passageLocation: { ...passageLocationOf(body, 'Level the bracket.', 1), fingerprint: 1 },
    };
    const arrival = await arriveAtSearchPassage(shown(body), landing);
    expect(arrival).toEqual({ findTarget: { pattern: 'bracket', matchIndex: 0 }, passageHighlight: null });
    expect(mocks.renderNoteMarkdown).not.toHaveBeenCalled();
  });
});
