import { describe, expect, it } from 'vitest';
import { derivePreviewText, displayTitle, stripMarkdownLine } from './utils';

describe('stripMarkdownLine', () => {
  it.each([
    ['## Heading', 'Heading'],
    ['> quoted *text*', 'quoted text'],
    ['> > nested', 'nested'],
    ['- bullet', 'bullet'],
    ['12. numbered', 'numbered'],
    ['- [ ] open task', 'open task'],
    ['- [x] done task', 'done task'],
    ['**bold** and __strong__ and ~~gone~~', 'bold and strong and gone'],
    ['an _emphasised_ word', 'an emphasised word'],
    ['keep snake_case_names', 'keep snake_case_names'],
    ['run `npm test` now', 'run npm test now'],
    ['see [the docs](https://example.com) here', 'see the docs here'],
    ['![a diagram](img.png) below', 'a diagram below'],
    ['[[Other note]] and [[target|alias]]', 'Other note and alias'],
    ['```ts', ''],
    ['---', ''],
    ['|---|---|', ''],
    ['| :--- | ---: |', ''],
    // Prose that merely starts with dashes is not a rule.
    ['--- Meeting notes', '--- Meeting notes'],
  ])('%s → %s', (line, expected) => {
    expect(stripMarkdownLine(line)).toBe(expected);
  });
});

describe('displayTitle', () => {
  it('derives an untitled note’s title from its first body line, without markdown', () => {
    expect(displayTitle('', '', '\n## **Insulation** notes\nmore')).toBe('Insulation notes');
  });
});

describe('text the rendered note hides', () => {
  it('never reaches a borrowed title or preview', () => {
    const body = '%%ask Ana\nabout this%%\nThe key is ||15 kWh|energy||\nThen ||c1::more|| text';
    expect(displayTitle('', '', body)).toBe('The key is …');
    expect(derivePreviewText('', '', body)).toBe('Then … text');
    expect(displayTitle('', 'Summary ||secret|| line')).toBe('Summary … line');
  });

  it('is dropped when a list preview cuts the body inside a comment', () => {
    expect(displayTitle('', '', 'Visible line\n%%private thoughts that go on')).toBe('Visible line');
    expect(derivePreviewText('Title', '', 'Visible line\n%%private thoughts that go on')).toBe('Visible line');
  });

  it('leaves stored titles and ordinary text alone', () => {
    expect(displayTitle('a ||b|| %%c%%', '', 'Body')).toBe('a ||b|| %%c%%');
    expect(displayTitle('', '', 'Take 50%% off, A | B | C')).toBe('Take 50%% off, A | B | C');
  });
});

describe('derivePreviewText', () => {
  it('stops reading a long body once the preview is full', () => {
    const longBody = Array.from({ length: 5000 }, (_, index) => `line ${index}`).join('\n');
    const preview = derivePreviewText('Title', '', longBody) ?? '';
    expect(preview.startsWith('line 0 line 1')).toBe(true);
    expect(preview.length).toBeLessThanOrEqual(281);
  });

  it('uses the summary when the note has a title', () => {
    expect(derivePreviewText('Title', 'A summary', 'Body text')).toBe('A summary');
  });

  it('falls back to the body when there is no summary', () => {
    expect(derivePreviewText('Title', '', '# Heading\n- item one\n- item two')).toBe('Heading item one item two');
  });

  it('skips a summary that repeats the title', () => {
    expect(derivePreviewText('Title', 'Title', 'Body text')).toBe('Body text');
  });

  it('drops the body line an untitled note borrowed as its title', () => {
    const body = '# Loft insulation\n\nRockwool *between* joists, [see guide](http://x).';
    expect(displayTitle('', '', body)).toBe('Loft insulation');
    expect(derivePreviewText('', '', body)).toBe('Rockwool between joists, see guide.');
  });

  it('treats placeholder titles as untitled', () => {
    expect(derivePreviewText('New Note', '', 'First line\nSecond line')).toBe('Second line');
  });

  it('uses the rest of the summary, else the body, when the summary supplied the title', () => {
    expect(derivePreviewText('', 'Summary title\nmore summary', 'Body')).toBe('more summary');
    expect(derivePreviewText('', 'Summary title', 'Body')).toBe('Body');
  });

  it('is undefined when nothing is left', () => {
    expect(derivePreviewText('', '', 'Only line')).toBeUndefined();
    expect(derivePreviewText('Title', '', '')).toBeUndefined();
  });

  it('keeps the whole body when its first line has no prose to borrow', () => {
    expect(derivePreviewText('', '', '```\ncode line')).toBe('code line');
  });
});
