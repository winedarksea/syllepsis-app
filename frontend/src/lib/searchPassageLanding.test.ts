import { describe, expect, it } from 'vitest';
import { readRenderedFindText, type RenderedFindText } from '../editor/renderedFindText';
import type { SearchHitPassage } from '../types';
import { findPatternForPassage, locatePassageFindTarget, searchPassageLanding } from './searchPassageLanding';

/** The note as Read mode shows it: positions are taken from the rendered text, as Find's are. */
function rendered(html: string): RenderedFindText {
  const container = document.createElement('div');
  container.innerHTML = html;
  return readRenderedFindText(container, 'markdown');
}

const JOURNAL = rendered([
  '<p>Running log.</p>',
  '<h2>Trial 14</h2>',
  '<p>Its mounting angle was about 4° below horizontal.</p>',
  '<h2>Trial 15</h2>',
  '<p>Nothing to report.</p>',
  '<h2>Trial 17</h2>',
  '<p>Checked the mounting angle again after Trial 14.</p>',
].join('\n'));

function literal(heading: string | null, quote: string, excerpt = quote): SearchHitPassage {
  return { heading, heading_slug: null, excerpt, quote, match_kind: 'literal' };
}

describe('findPatternForPassage', () => {
  it('prefers the whole query when the quote holds it', () => {
    expect(findPatternForPassage('Mounting Angle', literal('Trial 17', 'Checked the mounting angle again.'))).toBe('Mounting Angle');
  });

  it('falls back to the longest query word in the quote', () => {
    expect(findPatternForPassage('angle of mounting', literal(null, 'the mounting bracket'))).toBe('mounting');
  });

  it('uses the quote for a meaning passage', () => {
    const meaning: SearchHitPassage = { heading: null, heading_slug: null, excerpt: 'x', quote: 'The bracket tilt.', match_kind: 'meaning' };
    expect(findPatternForPassage('mounting angle', meaning)).toBe('The bracket tilt.');
  });
});

describe('searchPassageLanding', () => {
  it('carries the body range with its fingerprint, and none for an entry stored without them', () => {
    const range = { byte_start: 4, byte_end: 20 };
    const located = { ...literal('Trial 17', 'Checked it.'), passage_range: range, passage_fingerprint: 7 };
    expect(searchPassageLanding('checked', located).passageLocation).toEqual({ range, fingerprint: 7 });
    expect(searchPassageLanding('checked', literal('Trial 17', 'Checked it.')).passageLocation).toBeNull();
  });
});

describe('locatePassageFindTarget', () => {
  it('lands on the query match inside the second passage ("2 of 2")', () => {
    const landing = searchPassageLanding('mounting angle', literal('Trial 17', 'Checked the mounting angle again after Trial 14.'));
    expect(locatePassageFindTarget(JOURNAL, landing)).toEqual({ pattern: 'mounting angle', matchIndex: 1 });
  });

  it('is not shifted by a link URL holding the pattern before the passage', () => {
    // The raw markdown has "angle" twice (the URL and the sentence); the rendered page once.
    const note = rendered('<p>See <a href="https://example.com/angle">source</a>.</p>\n<h2>Trial 17</h2>\n<p>Mounting angle was 30 degrees.</p>');
    const landing = searchPassageLanding('angle', literal('Trial 17', 'Mounting angle was 30 degrees.'));
    expect(locatePassageFindTarget(note, landing)).toEqual({ pattern: 'angle', matchIndex: 0 });
  });

  it('tells a repeated quote apart by the heading above it', () => {
    const note = rendered('<h2>Setup</h2><p>Level the bracket.</p><h2>Trial 2</h2><p>Level the bracket.</p>');
    const landing = searchPassageLanding('bracket', literal('Trial 2', 'Level the bracket.'));
    expect(locatePassageFindTarget(note, landing)).toEqual({ pattern: 'bracket', matchIndex: 1 });
  });

  it('compares headings as shown, whatever their markup or underline style', () => {
    const note = rendered('<p>Level the bracket.</p><h2><em>Trial</em>\n2</h2><p>Level the bracket.</p>');
    const landing = searchPassageLanding('bracket', literal('Trial 2', 'Level the bracket.'));
    expect(locatePassageFindTarget(note, landing)?.matchIndex).toBe(1);
  });

  it('picks the occurrence above every heading for a passage without a heading', () => {
    const note = rendered('<p>Level the bracket.</p><h2>Trial 2</h2><p>Level the bracket.</p>');
    const landing = searchPassageLanding('bracket', literal(null, 'Level the bracket.'));
    expect(locatePassageFindTarget(note, landing)?.matchIndex).toBe(0);
  });

  it('tells a one-word quote repeated under one heading apart by the excerpt around it', () => {
    // Core quotes the bare word when the sentence holds markup; the excerpt is the paragraph.
    const note = rendered('<h2>Trial 17</h2>\n<p>Mounting plate ordered.</p>\n<p>The <strong>mounting</strong> angle\nwas off.</p>');
    const landing = searchPassageLanding('mounting', literal('Trial 17', 'mounting', 'The mounting angle was off.'));
    expect(locatePassageFindTarget(note, landing)).toEqual({ pattern: 'mounting', matchIndex: 1 });
  });

  it('reads a cut excerpt without its ellipses', () => {
    const note = rendered('<h2>Log</h2><p>Mounting plate ordered.</p><p>Then the long mounting angle check began.</p>');
    const landing = searchPassageLanding('mounting', literal('Log', 'mounting', '…long mounting angle…'));
    expect(locatePassageFindTarget(note, landing)?.matchIndex).toBe(1);
  });

  it('finds Unicode text and keeps the index in Find coordinates', () => {
    const note = rendered('<p>Azimuth θ is −90°.</p><h2>Später</h2><p>Die Größe des Winkels θ.</p>');
    const landing = searchPassageLanding('Größe', literal('Später', 'Die Größe des Winkels θ.'));
    expect(locatePassageFindTarget(note, landing)).toEqual({ pattern: 'Größe', matchIndex: 0 });
  });

  it('picks the quote occurrence inside the located passage over the heading and excerpt clues', () => {
    const note = rendered('<h2>Log</h2><p>Level the bracket.</p><p>Level the bracket.</p>');
    const landing = searchPassageLanding('bracket', literal('Log', 'Level the bracket.'));
    const secondParagraph = { start: note.text.lastIndexOf('Level'), end: note.text.length };
    expect(locatePassageFindTarget(note, landing)).toEqual({ pattern: 'bracket', matchIndex: 0 });
    expect(locatePassageFindTarget(note, landing, secondParagraph)).toEqual({ pattern: 'bracket', matchIndex: 1 });
  });

  it('returns null when the quote is no longer in the note (stale passage)', () => {
    const landing = searchPassageLanding('mounting angle', literal('Trial 17', 'A sentence since deleted mounting angle.'));
    expect(locatePassageFindTarget(JOURNAL, landing)).toBeNull();
  });

  it('uses the quote itself when the prefilled pattern is not in it', () => {
    const landing = { quote: 'Nothing to report.', heading: 'Trial 15', excerpt: 'Nothing to report.', findPattern: 'absent', passageLocation: null };
    expect(locatePassageFindTarget(JOURNAL, landing)).toEqual({ pattern: 'Nothing to report.', matchIndex: 0 });
  });
});
