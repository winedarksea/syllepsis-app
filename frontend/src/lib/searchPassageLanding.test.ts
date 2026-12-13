import { describe, expect, it } from 'vitest';
import type { SearchHitPassage } from '../types';
import { findPatternForPassage, locatePassageFindTarget, searchPassageLanding } from './searchPassageLanding';

const JOURNAL_BODY = [
  'Running log.',
  '## Trial 14',
  'Its mounting angle was about 4° below horizontal.',
  '## Trial 15',
  'Nothing to report.',
  '## Trial 17',
  'Checked the mounting angle again after Trial 14.',
].join('\n\n');

function literal(heading: string | null, quote: string): SearchHitPassage {
  return { heading, excerpt: quote, quote, match_kind: 'literal' };
}

describe('findPatternForPassage', () => {
  it('prefers the whole query when the quote holds it', () => {
    expect(findPatternForPassage('Mounting Angle', literal('Trial 17', 'Checked the mounting angle again.'))).toBe('Mounting Angle');
  });

  it('falls back to the longest query word in the quote', () => {
    expect(findPatternForPassage('angle of mounting', literal(null, 'the mounting bracket'))).toBe('mounting');
  });

  it('uses the quote for a meaning passage', () => {
    const meaning: SearchHitPassage = { heading: null, excerpt: 'x', quote: 'The bracket tilt.', match_kind: 'meaning' };
    expect(findPatternForPassage('mounting angle', meaning)).toBe('The bracket tilt.');
  });
});

describe('locatePassageFindTarget', () => {
  it('lands on the query match inside the second passage ("2 of 2")', () => {
    const landing = searchPassageLanding('mounting angle', literal('Trial 17', 'Checked the mounting angle again after Trial 14.'));
    expect(locatePassageFindTarget(JOURNAL_BODY, landing)).toEqual({ pattern: 'mounting angle', matchIndex: 1 });
  });

  it('tells a repeated quote apart by the heading above it', () => {
    const body = '## Setup\n\nLevel the bracket.\n\n## Trial 2\n\nLevel the bracket.\n';
    const landing = searchPassageLanding('bracket', literal('Trial 2', 'Level the bracket.'));
    expect(locatePassageFindTarget(body, landing)).toEqual({ pattern: 'bracket', matchIndex: 1 });
  });

  it('matches headings written with markdown emphasis and closing hashes', () => {
    const body = 'Level the bracket.\n\n## *Trial* 2 ##\n\nLevel the bracket.\n';
    const landing = searchPassageLanding('bracket', literal('Trial 2', 'Level the bracket.'));
    expect(locatePassageFindTarget(body, landing)?.matchIndex).toBe(1);
  });

  it('picks the occurrence above every heading for a passage without a heading', () => {
    const body = 'Level the bracket.\n\n## Trial 2\n\nLevel the bracket.\n';
    const landing = searchPassageLanding('bracket', literal(null, 'Level the bracket.'));
    expect(locatePassageFindTarget(body, landing)?.matchIndex).toBe(0);
  });

  it('ignores heading-like lines inside code fences', () => {
    const body = '## Trial 2\n\n```\n# not a heading\n```\n\nLevel the bracket.\n\n## Trial 3\n\nLevel the bracket.\n';
    const landing = searchPassageLanding('bracket', literal('Trial 2', 'Level the bracket.'));
    expect(locatePassageFindTarget(body, landing)?.matchIndex).toBe(0);
  });

  it('finds Unicode text and keeps the index in Find coordinates', () => {
    const body = 'Azimuth θ is −90°.\n\n## Später\n\nDie Größe des Winkels θ.\n';
    const landing = searchPassageLanding('Größe', literal('Später', 'Die Größe des Winkels θ.'));
    expect(locatePassageFindTarget(body, landing)).toEqual({ pattern: 'Größe', matchIndex: 0 });
  });

  it('returns null when the quote is no longer in the body (stale passage)', () => {
    const landing = searchPassageLanding('mounting angle', literal('Trial 17', 'A sentence since deleted mounting angle.'));
    expect(locatePassageFindTarget(JOURNAL_BODY, landing)).toBeNull();
  });

  it('uses the quote itself when the prefilled pattern is not in it', () => {
    const landing = { quote: 'Nothing to report.', heading: 'Trial 15', findPattern: 'absent' };
    expect(locatePassageFindTarget(JOURNAL_BODY, landing)).toEqual({ pattern: 'Nothing to report.', matchIndex: 0 });
  });
});
