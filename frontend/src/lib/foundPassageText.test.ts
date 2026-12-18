import { describe, expect, it } from 'vitest';
import { passageLocationOf } from '../test/passageLocationFixture';
import type { SearchHitPassage } from '../types';
import { foundPassageText } from './foundPassageText';

const BODY = '# Log\n\n## Seals\n\nThe seal held at **10 bar** after the retest.\n\n- spare seal kit\n\nTail.';

function passageAt(body: string, shownText: string): SearchHitPassage {
  const { range, fingerprint } = passageLocationOf(body, shownText);
  return {
    heading: 'Seals', heading_slug: 'seals', excerpt: '…held at 10 bar after…', quote: 'after the retest.', match_kind: 'literal',
    passage_range: range, passage_fingerprint: fingerprint,
  };
}

describe('foundPassageText', () => {
  it('widens the range to whole lines, taking its markers and closing markup', () => {
    const passage = passageAt(BODY, 'The seal held at **10 bar');
    expect(foundPassageText(BODY, passage)).toEqual({ text: 'The seal held at **10 bar** after the retest.', isWholePassage: true });
    expect(foundPassageText(BODY, passageAt(BODY, 'spare seal kit')).text).toBe('- spare seal kit');
  });

  it('falls back to the quote, then the excerpt, when the note changed since the search', () => {
    const passage = passageAt(BODY, 'The seal held at **10 bar');
    const edited = BODY.replace('# Log', '# Pump log');
    expect(foundPassageText(edited, passage)).toEqual({ text: 'after the retest.', isWholePassage: false });
    expect(foundPassageText('Rewritten entirely.', passage)).toEqual({ text: 'held at 10 bar after', isWholePassage: false });
  });
});
