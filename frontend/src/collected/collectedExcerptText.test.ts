import { describe, expect, it } from 'vitest';
import { currentPassageExcerpt, noteExcerpt } from './collectedExcerptText';
import { JOURNAL_BODY, collectedPassage } from './collectedNotesTestFixtures';

describe('currentPassageExcerpt', () => {
  it('shows the search excerpt while the note still reads that way', () => {
    expect(currentPassageExcerpt(JOURNAL_BODY, collectedPassage())).toBe('The bias persisted after leveling. Brackets were level.');
  });

  it('never shows text hidden since, even around words that are still visible', () => {
    const body = JOURNAL_BODY.replace('Brackets were level.', '||Brackets were level.|| %%check this%%');
    expect(currentPassageExcerpt(body, collectedPassage())).toBe('The bias persisted after leveling. …');
  });

  it('shows nothing when the passage itself is hidden or gone', () => {
    expect(currentPassageExcerpt('%%The bias persisted after leveling. Brackets were level.%%', collectedPassage())).toBeNull();
    expect(currentPassageExcerpt('Rewritten.', collectedPassage())).toBeNull();
  });

  it('does not show a cloze the search excerpt cut in half', () => {
    const passage = collectedPassage({ quote: 'The answer is', excerpt: 'The answer is ||forty…' });
    expect(currentPassageExcerpt('The answer is ||forty-two|| degrees.', passage)).toBe('The answer is … degrees.');
  });
});

describe('noteExcerpt', () => {
  it('prefers the summary, else the opening prose without tables, masked', () => {
    expect(noteExcerpt({ summary: 'Short ||secret|| summary', body: 'Body.' }, 'T')).toBe('Short … summary');
    expect(noteExcerpt({ summary: '', body: '# Setup\n\nTwelve ||hidden|| speakers.\n\n| A | B |\n|---|---|' }, 'T')).toBe('Twelve … speakers.');
  });

  it('is null when it would only repeat the title', () => {
    expect(noteExcerpt({ summary: '', body: 'Only line' }, 'Only line')).toBeNull();
  });
});
