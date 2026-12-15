import { describe, expect, it } from 'vitest';
import type { HeadingSplitPoint } from '../types';
import { matchOutlineHeadingToSplitPoint } from './outlineHeadingSplitPoint';

const utf8Length = (text: string) => new TextEncoder().encode(text).length;

/** Split points as core lists them, at the given UTF-16 positions of level-2 headings. */
function splitPointsAt(body: string, ...indexes: number[]): HeadingSplitPoint[] {
  return indexes.map((index) => ({
    level: 2, text: body.slice(index).split('\n')[0].replace(/^#+ /, ''), byte_start: utf8Length(body.slice(0, index)),
  }));
}

const REPEATED = '## Setup\n\ncafé 30°\n\n## Setup\n\nb\n\n## Setup\n\nc';
const SECOND_SETUP = REPEATED.indexOf('## Setup', 1);
const THIRD_SETUP = REPEATED.lastIndexOf('## Setup');
const REPEATED_POINTS = splitPointsAt(REPEATED, SECOND_SETUP, THIRD_SETUP);

describe('matchOutlineHeadingToSplitPoint', () => {
  it('finds each repeat of a heading by its position, after the one core leaves out', () => {
    const matchAt = (headingIndex: number) => (
      matchOutlineHeadingToSplitPoint({ headingIndex, outlinedBody: REPEATED }, REPEATED, REPEATED_POINTS)
    );
    expect(matchAt(0)).toEqual({ kind: 'starts-the-note', headingText: 'Setup' });
    expect(matchAt(1)).toEqual({ kind: 'split-point', splitPoint: REPEATED_POINTS[0] });
    expect(matchAt(2)).toEqual({ kind: 'split-point', splitPoint: REPEATED_POINTS[1] });
  });

  it('follows text typed since the outline was read, as long as the headings are the same', () => {
    const typedOn = REPEATED.replace('café', 'café and more');
    const points = splitPointsAt(typedOn, typedOn.indexOf('## Setup', 1), typedOn.lastIndexOf('## Setup'));
    expect(matchOutlineHeadingToSplitPoint({ headingIndex: 2, outlinedBody: REPEATED }, typedOn, points))
      .toEqual({ kind: 'split-point', splitPoint: points[1] });
  });

  it('matches nothing once the headings changed', () => {
    const withNewHeading = `Intro\n\n## New\n\n${REPEATED}`;
    const points = splitPointsAt(
      withNewHeading, ...Array.from(withNewHeading.matchAll(/^## /gm), (match) => match.index),
    );
    expect(matchOutlineHeadingToSplitPoint({ headingIndex: 2, outlinedBody: REPEATED }, withNewHeading, points))
      .toEqual({ kind: 'not-found' });
  });

  it('matches nothing when core’s list disagrees with the outline about what is a heading', () => {
    const body = `Intro\n\n${REPEATED}`;
    const firstSetup = body.indexOf('## Setup');
    const points = splitPointsAt(body, firstSetup, body.indexOf('## Setup', firstSetup + 1));
    for (const headingIndex of [0, 1, 2]) {
      expect(matchOutlineHeadingToSplitPoint({ headingIndex, outlinedBody: body }, body, points)).toEqual({ kind: 'not-found' });
    }
  });
});
